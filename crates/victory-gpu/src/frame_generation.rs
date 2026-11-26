//! Opt-in FSR 3 frame interpolation on the host DX12 swap chain.
//!
//! Uses the real depth, motion vectors and camera projection supplied to
//! the title's temporal upscaler. No duplicated/blended frames or guessed
//! motion vectors. Serialized with presentation; async compute is disabled
//! until the title's ahead-of-time recording has a temporal resource ring.
use crate::fidelityfx::{Api, Backend, Call, Header, Override, Resource, Version, check, version};
use std::ffi::c_void;
use std::path::Path;
use std::ptr::null_mut;
use std::sync::{Arc, OnceLock};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::{Common::*, *};
use windows::core::Interface;

static API: OnceLock<Arc<Api>> = OnceLock::new();

pub fn requested() -> Result<bool, String> {
    match std::env::var("VICTORY_FRAME_GENERATION") {
        Err(std::env::VarError::NotPresent) => Ok(false),
        Ok(value) => match value.trim().to_ascii_lowercase().as_str() {
            "0" | "off" => Ok(false),
            "fsr3" => Ok(true),
            _ => Err("VICTORY_FRAME_GENERATION: expected off or fsr3 (DLSS FG requires newer NVIDIA hardware)".into()),
        },
        Err(e) => Err(e.to_string()),
    }
}

/// Call before loading the title. Missing DLLs are reported before any
/// title code executes; merely enabling a switch never pretends FG works.
pub fn initialize(dir: &Path) -> Result<(), String> {
    let api = Api::load(&dir.join("amd_fidelityfx_framegeneration_dx12.dll"))?;
    API.set(Arc::new(api))
        .map_err(|_| "Frame Generation is already initialized".into())
}

pub(crate) fn enabled() -> bool {
    API.get().is_some()
}

/// Inputs at the same point in the command stream as temporal upscaling.
/// Resource pointers are borrowed for the synchronous recording call;
/// the caller's host command list retains their owning COM references.
pub struct TemporalInputs {
    pub depth: Resource,
    pub motion: Resource,
    pub render: [u32; 2],
    pub output: [u32; 2],
    pub jitter: [f32; 2],
    pub motion_scale: [f32; 2],
    pub frame_ms: f32,
    pub reset: bool,
    pub near: f32,
    pub far: f32,
    pub fov: f32,
    pub meters: f32,
    pub upscale_flags: u32,
}

impl TemporalInputs {
    fn valid(&self) -> bool {
        !self.depth.resource.is_null()
            && !self.motion.resource.is_null()
            && self
                .render
                .iter()
                .zip(self.output)
                .all(|(&r, d)| r > 0 && r <= d)
            && self
                .jitter
                .iter()
                .chain(&self.motion_scale)
                .all(|v| v.is_finite())
            && self.frame_ms.is_finite()
            && self.frame_ms > 0.0
            && self.near.is_finite()
            && self.far.is_finite()
            && self.fov.is_finite()
            && self.fov > 0.0
            && self.fov < std::f32::consts::PI
            && self.meters.is_finite()
            && self.meters > 0.0
    }
}

#[repr(C)]
struct CreateSwap {
    header: Header,
    swap: *mut *mut c_void,
    hwnd: HWND,
    desc: *const DXGI_SWAP_CHAIN_DESC1,
    fullscreen: *const c_void,
    factory: *mut c_void,
    queue: *mut c_void,
}

#[repr(C)]
struct CreateEffect {
    header: Header,
    flags: u32,
    display: [u32; 2],
    max_render: [u32; 2],
    format: u32,
}

#[repr(C)]
struct Configure {
    header: Header,
    swap: *mut c_void,
    present_callback: Option<unsafe extern "C" fn(*mut c_void, *mut c_void) -> u32>,
    present_user: *mut c_void,
    generation_callback: Option<unsafe extern "C" fn(*mut Header, *mut c_void) -> u32>,
    generation_user: *mut c_void,
    enabled: bool,
    asynchronous: bool,
    hudless: Resource,
    flags: u32,
    only_generated: bool,
    rect: [i32; 4],
    frame_id: u64,
}

/// Legacy prepare is intentional: the non-ML FSR 3 provider accepts the
/// exact camera projection exposed by FFX upscaling, without inventing
/// world-space camera axes required by ML frame interpolation.
#[repr(C)]
struct Prepare {
    header: Header,
    frame_id: u64,
    flags: u32,
    list: *mut c_void,
    render: [u32; 2],
    jitter: [f32; 2],
    motion_scale: [f32; 2],
    frame_ms: f32,
    unused_reset: bool,
    near: f32,
    far: f32,
    fov: f32,
    meters: f32,
    depth: Resource,
    motion: Resource,
}

struct Callback {
    context: *mut c_void,
    dispatch: Call,
    calls: std::sync::atomic::AtomicU64,
}

// SAFETY: the SDK callback is invoked during Present, while the host
// presenter mutex excludes prepare, configure, resize and destruction.
unsafe extern "C" fn generate(desc: *mut Header, user: *mut c_void) -> u32 {
    if desc.is_null() || user.is_null() {
        return 6;
    }
    // SAFETY: boxed Callback is retained until callbacks are disabled and
    // the SDK's outstanding presents have completed. It never moves.
    let callback = unsafe { &mut *user.cast::<Callback>() };
    // SAFETY: the SDK supplies its own typed generation descriptor.
    let code = unsafe { (callback.dispatch)(&raw mut callback.context, desc) };
    if code == 0
        && callback
            .calls
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            == 0
    {
        tracing::info!("FSR 3: first frame interpolation dispatched successfully");
    }
    code
}

struct Effect {
    callback: Box<Callback>,
    flags: u32,
    display: [u32; 2],
    // Creation chain is retained until SDK destruction.
    _description: Box<CreateEffect>,
    _backend: Box<Backend>,
    _version: Box<Version>,
    _provider: Box<Override>,
}

/// One private proxy swap chain. Owned inside Host::presenter's mutex.
pub(crate) struct Generator {
    api: Arc<Api>,
    swap_context: *mut c_void,
    swap: IDXGISwapChain4,
    effect: Option<Effect>,
    next_id: u64,
    pending: Option<(u64, u64)>, // presentation sequence, SDK frame ID
    prepared_presentation: Option<u64>,
    failed: bool,
}

// SAFETY: COM objects are free-threaded; every use including the callback
// is serialized by the presenter mutex and SDK wait-for-presents calls.
unsafe impl Send for Generator {}

fn flags(upscale: u32, format: DXGI_FORMAT) -> u32 {
    // FSR upscale flags: HDR bit 0, display MVs bit 1, jitter cancellation
    // bit 2, inverted depth bit 3, infinite depth bit 4. Async stays off.
    // Upscaling normally reads HDR scene color BEFORE tonemapping. FG
    // reads the FINAL swap chain: its HDR flag must follow that format.
    (upscale & 0x1e)
        | if matches!(format, DXGI_FORMAT_R16G16B16A16_FLOAT) {
            1 << 5
        } else {
            0
        }
}

fn surface(format: DXGI_FORMAT) -> Option<u32> {
    Some(match format {
        DXGI_FORMAT_R8G8B8A8_UNORM => 10,
        DXGI_FORMAT_B8G8R8A8_UNORM => 14,
        DXGI_FORMAT_R16G16B16A16_FLOAT => 4,
        DXGI_FORMAT_R10G10B10A2_UNORM => 17,
        _ => return None,
    })
}

impl Generator {
    pub(crate) fn create(
        device: &ID3D12Device,
        queue: &ID3D12CommandQueue,
        factory: &IDXGIFactory2,
        hwnd: HWND,
        desc: &DXGI_SWAP_CHAIN_DESC1,
    ) -> Result<Self, String> {
        let api = API.get().ok_or("Frame Generation not initialized")?.clone();
        if !matches!(
            desc.Format,
            DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_R10G10B10A2_UNORM
        ) {
            return Err(
                "initial Frame Generation integration requires an SDR RGBA8/BGRA8/RGB10A2 swap chain"
                    .into(),
            );
        }
        surface(desc.Format).ok_or("unsupported Frame Generation swap-chain format")?;
        // Require a real non-ML FSR 3 provider on this adapter up front.
        let available = api.versions(0x2_0001, device)?;
        if !available
            .iter()
            .any(|(_, name)| version(name).is_some_and(|v| v[0] == 3))
        {
            return Err(format!("no FSR 3 frame-generation provider: {available:?}"));
        }
        let mut api_version = Version {
            header: Header::new(0x3_000b),
            version: 4 << 22,
        };
        let mut raw_swap = null_mut();
        let mut create = CreateSwap {
            header: Header {
                kind: 0x3_0006,
                next: &mut api_version.header,
            },
            swap: &mut raw_swap,
            hwnd,
            desc,
            fullscreen: null_mut(),
            factory: factory.as_raw(),
            queue: queue.as_raw(),
        };
        let mut swap_context = null_mut();
        // SAFETY: SDK 2.4's CreateForHwnd descriptor and version chain.
        check(
            unsafe { (api.create)(&mut swap_context, &mut create.header, null_mut()) },
            "create proxy swap chain",
        )?;
        if raw_swap.is_null() {
            // SAFETY: context, if any, belongs to this API.
            unsafe {
                (api.destroy)(&mut swap_context, null_mut());
            }
            return Err("Frame Generation returned no swap chain".into());
        }
        // SAFETY: SDK transfers one owned IDXGISwapChain4 reference.
        let swap = unsafe { IDXGISwapChain4::from_raw(raw_swap) };
        tracing::info!(
            "FSR 3 proxy swap chain created; interpolation waits for valid temporal inputs"
        );
        Ok(Self {
            api,
            swap_context,
            swap,
            effect: None,
            next_id: 0,
            pending: None,
            prepared_presentation: None,
            failed: false,
        })
    }

    pub(crate) fn swap(&self) -> windows::core::Result<IDXGISwapChain3> {
        self.swap.cast()
    }

    fn wait(&mut self) -> Result<(), String> {
        let mut desc = Header::new(0x3_0007);
        // SAFETY: a live swap-chain context; waits for its own presents.
        check(
            unsafe { (self.api.dispatch)(&mut self.swap_context, &mut desc) },
            "wait for presents",
        )
    }

    fn configure(&mut self, enabled: bool, frame_id: u64) -> Result<(), String> {
        let Some(effect) = self.effect.as_mut() else {
            return Ok(());
        };
        let user = (&raw mut *effect.callback).cast();
        let mut desc = Configure {
            header: Header::new(0x2_0002),
            swap: self.swap.as_raw(),
            present_callback: None,
            present_user: null_mut(),
            generation_callback: enabled.then_some(generate),
            generation_user: user,
            enabled,
            asynchronous: false,
            hudless: Resource::default(),
            flags: 0,
            only_generated: false,
            rect: [0, 0, effect.display[0] as i32, effect.display[1] as i32],
            frame_id,
        };
        // SAFETY: boxed callback and effect outlive all presents; serialized.
        check(
            unsafe { (self.api.configure)(&mut effect.callback.context, &mut desc.header) },
            "configure frame generation",
        )
    }

    fn create_effect(
        &mut self,
        device: &ID3D12Device,
        input: &TemporalInputs,
        format: DXGI_FORMAT,
    ) -> Result<(), String> {
        let available = self.api.versions(0x2_0001, device)?;
        let (id, name) = available
            .into_iter()
            .filter(|(_, n)| version(n).is_some_and(|v| v[0] == 3))
            .max_by_key(|(_, n)| version(n))
            .ok_or("no FSR 3 provider")?;
        let mut provider = Box::new(Override {
            header: Header::new(5),
            id,
        });
        let mut api_version = Box::new(Version {
            header: Header {
                kind: 0x2_000e,
                next: &mut provider.header,
            },
            version: (4 << 22) | 2,
        });
        let mut backend = Box::new(Backend {
            header: Header {
                kind: 2,
                next: &mut api_version.header,
            },
            device: device.as_raw(),
        });
        let mut description = Box::new(CreateEffect {
            header: Header {
                kind: 0x2_0001,
                next: &mut backend.header,
            },
            flags: flags(input.upscale_flags, format),
            display: input.output,
            max_render: input.output,
            format: surface(format).ok_or("unsupported format")?,
        });
        let mut context = null_mut();
        // SAFETY: all descriptors and the real host device are retained.
        check(
            unsafe { (self.api.create)(&mut context, &mut description.header, null_mut()) },
            "create FSR 3 effect",
        )?;
        self.effect = Some(Effect {
            callback: Box::new(Callback {
                context,
                dispatch: self.api.dispatch,
                calls: std::sync::atomic::AtomicU64::new(0),
            }),
            flags: description.flags,
            display: input.output,
            _description: description,
            _backend: backend,
            _version: api_version,
            _provider: provider,
        });
        tracing::info!(provider = name, output = ?input.output, "FSR 3 frame interpolation context created (non-ML, synchronous)");
        Ok(())
    }

    pub(crate) fn prepare(
        &mut self,
        device: &ID3D12Device,
        list: &ID3D12GraphicsCommandList,
        input: &TemporalInputs,
        presentation: u64,
        size: [u32; 2],
        format: DXGI_FORMAT,
    ) {
        if self.failed {
            return;
        }
        if self.prepared_presentation == Some(presentation) {
            // More than one temporal context in a presentation: do not
            // replace/free resources still referenced by an open list.
            self.pending = None;
            return;
        }
        if !input.valid() || input.output != size {
            self.pending = None;
            return;
        }
        let result = (|| {
            self.wait()?;
            if self.effect.as_ref().is_some_and(|e| {
                e.display != input.output || e.flags != flags(input.upscale_flags, format)
            }) {
                self.reset()?;
            }
            if self.effect.is_none() {
                self.create_effect(device, input, format)?;
            }
            // Disjoint IDs reset SDK history (legacy prepare ignores reset).
            self.next_id += if input.reset || self.pending.is_some() {
                2
            } else {
                1
            };
            let id = self.next_id;
            self.configure(true, id)?;
            let effect = self.effect.as_mut().ok_or("no frame-generation effect")?;
            let mut desc = Prepare {
                header: Header::new(0x2_0004),
                frame_id: id,
                flags: 0,
                list: list.as_raw(),
                render: input.render,
                jitter: input.jitter,
                motion_scale: input.motion_scale,
                frame_ms: input.frame_ms,
                unused_reset: false,
                near: input.near,
                far: input.far,
                fov: input.fov,
                meters: input.meters,
                depth: input.depth,
                motion: input.motion,
            };
            // SAFETY: real host inputs in their declared states on the
            // caller's open list; resources retained through submission.
            check(
                unsafe { (self.api.dispatch)(&mut effect.callback.context, &mut desc.header) },
                "prepare interpolation",
            )?;
            self.pending = Some((presentation, id));
            self.prepared_presentation = Some(presentation);
            Ok::<_, String>(())
        })();
        if let Err(error) = result {
            self.fail(error);
        }
    }

    pub(crate) fn before_present(&mut self, presentation: u64) {
        let ready = self.pending.take().filter(|&(p, _)| p == presentation);
        if ready.is_none() {
            self.next_id += 2;
            if let Err(error) = self.configure(false, self.next_id) {
                self.fail(error);
            }
        }
    }

    fn fail(&mut self, error: String) {
        tracing::error!(%error, "Frame Generation disabled; presenting native frames");
        self.pending = None;
        self.failed = true;
        if let Err(error) = self.configure(false, self.next_id) {
            // Continuing with an active invalid callback is unsafe.
            crate::host::fail(format_args!("could not disable Frame Generation: {error}"));
        }
    }

    pub(crate) fn reset(&mut self) -> Result<(), String> {
        self.pending = None;
        self.configure(false, self.next_id)?;
        self.wait()?;
        if let Some(mut effect) = self.effect.take() {
            // SAFETY: callbacks disabled, outstanding presents and caller's
            // game-queue work completed before resize/reconfiguration.
            check(
                unsafe { (self.api.destroy)(&mut effect.callback.context, null_mut()) },
                "destroy interpolation context",
            )?;
        }
        self.next_id += 2;
        Ok(())
    }
}

impl Drop for Generator {
    fn drop(&mut self) {
        // Host is process-lifetime in normal runs. Explicit owners must
        // settle their game queue before releasing this generator.
        if let Err(error) = self.reset() {
            crate::host::fail(format_args!("Frame Generation shutdown: {error}"));
        }
        // SAFETY: proxy work is finished; API remains alive through this call.
        unsafe {
            (self.api.destroy)(&mut self.swap_context, null_mut());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flags_preserve_depth_and_motion_conventions_without_enabling_async() {
        assert_eq!(flags(0x29, DXGI_FORMAT_R8G8B8A8_UNORM), 8);
        assert_eq!(flags(0x29, DXGI_FORMAT_R10G10B10A2_UNORM), 8);
        assert_eq!(flags(0x29, DXGI_FORMAT_R16G16B16A16_FLOAT), 0x28);
        assert_eq!(flags(0x1e, DXGI_FORMAT_B8G8R8A8_UNORM), 0x1e);
        assert_eq!(flags(0, DXGI_FORMAT_R8G8B8A8_UNORM), 0);
    }
    #[test]
    fn invalid_temporal_data_never_reaches_the_sdk() {
        let mut input = TemporalInputs {
            depth: Resource {
                resource: std::ptr::dangling_mut::<c_void>(),
                ..Default::default()
            },
            motion: Resource {
                resource: std::ptr::dangling_mut::<c_void>(),
                ..Default::default()
            },
            render: [1280, 720],
            output: [1920, 1080],
            jitter: [0.0; 2],
            motion_scale: [1280.0, 720.0],
            frame_ms: 33.333,
            reset: false,
            near: 0.1,
            far: 1000.0,
            fov: 1.0,
            meters: 1.0,
            upscale_flags: 0,
        };
        assert!(input.valid());
        input.frame_ms = f32::NAN;
        assert!(!input.valid());
        input.frame_ms = 33.333;
        input.jitter[0] = f32::INFINITY;
        assert!(!input.valid());
        input.jitter[0] = 0.0;
        input.render[0] = 1921;
        assert!(!input.valid());
        input.render[0] = 1280;
        input.depth.resource = null_mut();
        assert!(!input.valid());
    }
    #[test]
    fn sdk_abi_matches_windows_x64_headers() {
        assert_eq!(size_of::<Header>(), 16);
        assert_eq!(size_of::<Resource>(), 48);
        assert_eq!(size_of::<CreateEffect>(), 40);
        assert_eq!(size_of::<CreateSwap>(), 64);
        assert_eq!(size_of::<Configure>(), 144);
        assert_eq!(size_of::<Prepare>(), 184);
        assert_eq!(std::mem::offset_of!(Prepare, depth), 88);
        assert_eq!(std::mem::offset_of!(Configure, frame_id), 136);
    }

    #[test]
    #[ignore = "requires VICTORY_FIDELITYFX_DIR and a real DX12 GPU; synthetic inputs only"]
    fn synthetic_frames_use_the_real_fsr3_swap_chain() {
        use windows::Win32::UI::WindowsAndMessaging::*;
        use windows::core::w;
        let dir = std::env::var_os("VICTORY_FIDELITYFX_DIR").expect("SDK runtime folder");
        initialize(Path::new(&dir)).unwrap();
        let device = victory_shader::emit::host::create_preferred_device().unwrap();
        // SAFETY: a private, hidden test window. No title files or code.
        unsafe {
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("VIctory synthetic FG test"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                320,
                180,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                    Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                    ..Default::default()
                })
                .unwrap();
            let factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).unwrap();
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: 320,
                Height: 180,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 3,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                ..Default::default()
            };
            let mut generation = Generator::create(&device, &queue, &factory, hwnd, &desc).unwrap();
            let allocator: ID3D12CommandAllocator = device
                .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
                .unwrap();
            let list: ID3D12GraphicsCommandList = device
                .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
                .unwrap();
            list.Close().unwrap();
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                    NumDescriptors: 3,
                    ..Default::default()
                })
                .unwrap();
            let stride =
                device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV) as usize;
            let handle = |i: usize| D3D12_CPU_DESCRIPTOR_HANDLE {
                ptr: heap.GetCPUDescriptorHandleForHeapStart().ptr + stride * i,
            };
            let texture = |format| {
                let mut resource: Option<ID3D12Resource> = None;
                device
                    .CreateCommittedResource(
                        &D3D12_HEAP_PROPERTIES {
                            Type: D3D12_HEAP_TYPE_DEFAULT,
                            ..Default::default()
                        },
                        D3D12_HEAP_FLAG_NONE,
                        &D3D12_RESOURCE_DESC {
                            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                            Width: 160,
                            Height: 90,
                            DepthOrArraySize: 1,
                            MipLevels: 1,
                            Format: format,
                            SampleDesc: DXGI_SAMPLE_DESC {
                                Count: 1,
                                Quality: 0,
                            },
                            Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                            ..Default::default()
                        },
                        D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                        None,
                        &mut resource,
                    )
                    .unwrap();
                resource.unwrap()
            };
            let depth = texture(DXGI_FORMAT_R32_FLOAT);
            let motion = texture(DXGI_FORMAT_R16G16_FLOAT);
            device.CreateRenderTargetView(&depth, None, handle(0));
            device.CreateRenderTargetView(&motion, None, handle(1));
            let resource = |r: &ID3D12Resource, format| Resource {
                resource: r.as_raw(),
                description: [2, format, 160, 90, 1, 1, 0, 1],
                state: 4,
            };
            let mut input = TemporalInputs {
                depth: resource(&depth, 28),
                motion: resource(&motion, 18),
                render: [160, 90],
                output: [320, 180],
                jitter: [0.0; 2],
                motion_scale: [160.0, 90.0],
                frame_ms: 33.333,
                reset: false,
                near: 0.1,
                far: 1000.0,
                fov: 1.0,
                meters: 1.0,
                upscale_flags: 0,
            };
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            let event =
                windows::Win32::System::Threading::CreateEventW(None, false, false, None).unwrap();
            for frame in 1..=8 {
                if frame == 6 {
                    generation.reset().unwrap();
                    generation
                        .swap
                        .ResizeBuffers(3, 640, 360, desc.Format, DXGI_SWAP_CHAIN_FLAG(0))
                        .unwrap();
                    input.output = [640, 360];
                }
                input.reset = frame == 7;
                allocator.Reset().unwrap();
                list.Reset(&allocator, None).unwrap();
                list.ResourceBarrier(&[
                    crate::host::transition(
                        &depth,
                        D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                        D3D12_RESOURCE_STATE_RENDER_TARGET,
                    ),
                    crate::host::transition(
                        &motion,
                        D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                        D3D12_RESOURCE_STATE_RENDER_TARGET,
                    ),
                ]);
                list.ClearRenderTargetView(handle(0), &[0.5; 4], None);
                list.ClearRenderTargetView(handle(1), &[0.0; 4], None);
                list.ResourceBarrier(&[
                    crate::host::transition(
                        &depth,
                        D3D12_RESOURCE_STATE_RENDER_TARGET,
                        D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                    ),
                    crate::host::transition(
                        &motion,
                        D3D12_RESOURCE_STATE_RENDER_TARGET,
                        D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                    ),
                ]);
                if frame != 5 {
                    generation.prepare(&device, &list, &input, frame, input.output, desc.Format);
                    assert!(!generation.failed, "FSR prepare failed");
                    assert!(generation.pending.is_some());
                    if frame == 8 {
                        // A second temporal pass must not reuse/free the
                        // first pass's resources on this still-open list.
                        generation.prepare(
                            &device,
                            &list,
                            &input,
                            frame,
                            input.output,
                            desc.Format,
                        );
                        assert!(generation.pending.is_none());
                    }
                }
                let back: ID3D12Resource = generation
                    .swap
                    .GetBuffer(generation.swap.GetCurrentBackBufferIndex())
                    .unwrap();
                device.CreateRenderTargetView(&back, None, handle(2));
                list.ResourceBarrier(&[crate::host::transition(
                    &back,
                    D3D12_RESOURCE_STATE_PRESENT,
                    D3D12_RESOURCE_STATE_RENDER_TARGET,
                )]);
                list.ClearRenderTargetView(handle(2), &[0.1 * frame as f32, 0.2, 0.3, 1.0], None);
                list.ResourceBarrier(&[crate::host::transition(
                    &back,
                    D3D12_RESOURCE_STATE_RENDER_TARGET,
                    D3D12_RESOURCE_STATE_PRESENT,
                )]);
                list.Close().unwrap();
                queue.ExecuteCommandLists(&[Some(list.cast().unwrap())]);
                generation.before_present(frame);
                let status = generation.swap.Present(0, DXGI_PRESENT(0));
                assert!(status.is_ok(), "Present: {status:?}");
                generation.wait().unwrap();
                queue.Signal(&fence, frame).unwrap();
                fence.SetEventOnCompletion(frame, event).unwrap();
                assert_eq!(
                    windows::Win32::System::Threading::WaitForSingleObject(event, 10000),
                    windows::Win32::Foundation::WAIT_OBJECT_0
                );
            }
            let calls = generation
                .effect
                .as_ref()
                .unwrap()
                .callback
                .calls
                .load(std::sync::atomic::Ordering::Relaxed);
            assert!(calls > 0, "SDK never dispatched interpolation");
            eprintln!(
                "FSR 3 synthetic test: {calls} successful interpolation callbacks after resize"
            );
            generation.reset().unwrap();
            drop(generation);
            windows::Win32::Foundation::CloseHandle(event).unwrap();
            DestroyWindow(hwnd).unwrap();
            device.GetDeviceRemovedReason().unwrap();
        }
    }
}
