//! The graphics card: one device, a few small programs on it, and the surfaces they fill.
//!
//! It exists only while something moves. A driver takes some 80 MB for a device, whatever is done with it.
use skew_platform::image::Pixels;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::Fxc::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::LibraryLoader::*;

const CODE: &str = include_str!("scenes.hlsl");

/// A function of a library of Windows that is only loaded when it is needed, because the dock is the same program.
pub fn late(library: PCWSTR, name: PCSTR) -> Result<unsafe extern "system" fn() -> isize> {
    unsafe {
        let h = LoadLibraryExW(library, None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        GetProcAddress(h, name).ok_or_else(Error::from_thread)
    }
}

/// What the programs know about the moment; laid out as in `scenes.hlsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Now {
    pub place: [f32; 4],
    pub look: [f32; 4],
    /// Seconds, width by height, width, height.
    pub at: [f32; 4],
    /// How often a picture is turned to the right, and its sharpness.
    pub more: [f32; 4],
}

pub struct Gpu {
    pub dev: ID3D11Device,
    pub ctx: ID3D11DeviceContext,
    whole: ID3D11VertexShader,
    parts: RefCell<HashMap<String, ID3D11PixelShader>>,
    now: ID3D11Buffer,
    /// It is no graphics card, but the processor.
    pub soft: bool,
    /// It can decode video.
    pub video: bool,
}

type Compile = unsafe extern "system" fn(*const u8, usize, PCSTR, *const u8, *const u8, PCSTR, PCSTR, u32, u32, *mut Option<ID3DBlob>, *mut Option<ID3DBlob>) -> HRESULT;
/// Machine code for the graphics card. Kept, because a sleeping wallpaper needs it again when it wakes.
fn compile(part: &str, model: PCSTR) -> Result<Vec<u8>> {
    static KEPT: OnceLock<std::sync::Mutex<HashMap<String, Vec<u8>>>> = OnceLock::new();
    let mut kept = KEPT.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    if let Some(b) = kept.get(part) {
        return Ok(b.clone());
    }
    let entry = std::ffi::CString::new(part).map_err(|_| Error::from(E_INVALIDARG))?;
    unsafe {
        let f: Compile = std::mem::transmute(late(w!("d3dcompiler_47.dll"), s!("D3DCompile"))?);
        let (mut code, mut said) = (None, None);
        let r = f(CODE.as_ptr(), CODE.len(), PCSTR::null(), std::ptr::null(), std::ptr::null(), PCSTR(entry.as_ptr() as _), model, D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &mut code, &mut said);
        let bytes = |b: &ID3DBlob| std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()).to_vec();
        if let (Err(e), Some(s)) = (r.ok(), &said) {
            return Err(Error::new(e.code(), String::from_utf8_lossy(&bytes(s))));
        }
        r.ok()?;
        let b = bytes(&code.ok_or(Error::from(E_FAIL))?);
        kept.insert(part.into(), b.clone());
        Ok(b)
    }
}

impl Gpu {
    /// `soft`: on the processor, for a single picture.
    pub fn new(soft: bool) -> Result<Gpu> {
        unsafe {
            let (mut dev, mut ctx) = (None, None);
            let mut last = Error::empty();
            let (flags, video) = (D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT);
            let tries: &[_] = if soft { &[(D3D_DRIVER_TYPE_WARP, flags)] } else { &[(D3D_DRIVER_TYPE_HARDWARE, video), (D3D_DRIVER_TYPE_HARDWARE, flags), (D3D_DRIVER_TYPE_WARP, flags)] };
            let levels = [D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0];
            let mut how = flags;
            for (kind, f) in tries {
                match D3D11CreateDevice(None, *kind, HMODULE::default(), *f, Some(&levels), D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx)) {
                    Ok(()) => {
                        how = *f;
                        break;
                    }
                    Err(e) => last = e,
                }
            }
            let (Some(dev), Some(ctx)) = (dev, ctx) else { return Err(last) };
            let decodes = dev.cast::<ID3D11VideoDevice>().is_ok_and(|v| v.GetVideoDecoderProfileCount() > 0);
            if let Ok(m) = dev.cast::<ID3D11Multithread>() {
                // The decoder works on threads of its own.
                let _ = m.SetMultithreadProtected(true);
            }
            if let Ok(d) = dev.cast::<IDXGIDevice1>() {
                let _ = d.SetMaximumFrameLatency(1);
                // Whatever somebody is doing comes first.
                let _ = d.SetGPUThreadPriority(-3);
            }
            let adapter = dev.cast::<IDXGIDevice>().and_then(|d| d.GetAdapter()?.cast::<IDXGIAdapter1>()?.GetDesc1());
            let soft = adapter.is_ok_and(|a| a.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 || (a.VendorId, a.DeviceId) == (0x1414, 0x8c));
            let mut whole = None;
            dev.CreateVertexShader(&compile("whole", s!("vs_4_0"))?, None, Some(&mut whole))?;
            let mut now = None;
            let d = D3D11_BUFFER_DESC { ByteWidth: size_of::<Now>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() };
            dev.CreateBuffer(&d, None, Some(&mut now))?;
            let mut sampler = None;
            let clamp = D3D11_TEXTURE_ADDRESS_CLAMP;
            dev.CreateSamplerState(
                &D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR, AddressU: clamp, AddressV: clamp, AddressW: clamp, MaxLOD: f32::MAX, ..Default::default() },
                Some(&mut sampler),
            )?;
            ctx.PSSetSamplers(0, Some(&[sampler]));
            Ok(Gpu { dev, ctx, whole: whole.ok_or(Error::from(E_FAIL))?, parts: Default::default(), now: now.ok_or(Error::from(E_FAIL))?, soft, video: how == video && decodes })
        }
    }
    pub fn lost(&self) -> bool {
        unsafe { self.dev.GetDeviceRemovedReason().is_err() }
    }
    fn part(&self, name: &str) -> Result<ID3D11PixelShader> {
        if let Some(p) = self.parts.borrow().get(name) {
            return Ok(p.clone());
        }
        let mut p = None;
        unsafe { self.dev.CreatePixelShader(&compile(name, s!("ps_4_0"))?, None, Some(&mut p))? };
        let p = p.ok_or(Error::from(E_FAIL))?;
        self.parts.borrow_mut().insert(name.into(), p.clone());
        Ok(p)
    }
    /// Fill a target with a scene, or with `frame`, which shows a picture.
    pub fn draw(&self, to: &ID3D11RenderTargetView, size: (u32, u32), name: &str, now: &Now, picture: Option<&ID3D11ShaderResourceView>) -> Result<()> {
        unsafe {
            let (c, p) = (&self.ctx, self.part(name)?);
            c.UpdateSubresource(&self.now, 0, None, now as *const _ as _, 0, 0);
            c.OMSetRenderTargets(Some(&[Some(to.clone())]), None);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: size.0 as f32, Height: size.1 as f32, MaxDepth: 1.0, ..Default::default() }]));
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.VSSetShader(&self.whole, None);
            c.PSSetShader(&p, None);
            c.PSSetConstantBuffers(0, Some(&[Some(self.now.clone())]));
            c.PSSetShaderResources(0, Some(&[picture.cloned()]));
            c.Draw(3, 0);
            Ok(())
        }
    }
    pub fn texture(&self, w: u32, h: u32, usage: D3D11_USAGE, bind: u32, cpu: u32) -> Result<ID3D11Texture2D> {
        let d = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: usage,
            BindFlags: bind,
            CPUAccessFlags: cpu,
            MiscFlags: 0,
        };
        let mut t = None;
        unsafe { self.dev.CreateTexture2D(&d, None, Some(&mut t))? };
        t.ok_or(E_FAIL.into())
    }
    /// The same scene into memory.
    pub fn picture(&self, size: (u32, u32), name: &str, now: &Now, picture: Option<&ID3D11ShaderResourceView>) -> Result<Pixels> {
        unsafe {
            let t = self.texture(size.0, size.1, D3D11_USAGE_DEFAULT, D3D11_BIND_RENDER_TARGET.0 as u32, 0)?;
            let mut v = None;
            self.dev.CreateRenderTargetView(&t, None, Some(&mut v))?;
            self.draw(&v.ok_or(Error::from(E_FAIL))?, size, name, now, picture)?;
            let read = self.texture(size.0, size.1, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32)?;
            self.ctx.CopyResource(&read, &t);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(&read, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let mut bgra = Vec::with_capacity((size.0 * size.1 * 4) as usize);
            for y in 0..size.1 as usize {
                bgra.extend_from_slice(std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), size.0 as usize * 4));
            }
            self.ctx.Unmap(&read, 0);
            Ok(Pixels { w: size.0, h: size.1, bgra })
        }
    }
    /// A picture the programs can read, and that can be filled again.
    pub fn canvas(&self, w: u32, h: u32) -> Result<Canvas> {
        let t = self.texture(w, h, D3D11_USAGE_DEFAULT, D3D11_BIND_SHADER_RESOURCE.0 as u32, 0)?;
        let mut v = None;
        unsafe { self.dev.CreateShaderResourceView(&t, None, Some(&mut v))? };
        Ok(Canvas { texture: t, view: v.ok_or(Error::from(E_FAIL))?, w, h })
    }
    pub fn fill(&self, c: &Canvas, bgra: *const u8, pitch: u32) {
        unsafe { self.ctx.UpdateSubresource(&c.texture, 0, None, bgra as _, pitch, 0) }
    }
}
pub struct Canvas {
    pub texture: ID3D11Texture2D,
    pub view: ID3D11ShaderResourceView,
    pub w: u32,
    pub h: u32,
}

/// What a window shows.
pub struct Chain {
    chain: IDXGISwapChain1,
    pub size: (u32, u32),
}
impl Chain {
    /// If `size` is smaller than the window, Windows stretches it.
    pub fn new(g: &Gpu, window: HWND, size: (u32, u32)) -> Result<Chain> {
        unsafe {
            let f: IDXGIFactory2 = g.dev.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
            let d = DXGI_SWAP_CHAIN_DESC1 {
                Width: size.0,
                Height: size.1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                ..Default::default()
            };
            let chain = f.CreateSwapChainForHwnd(&g.dev, window, &d, None, None)?;
            let _ = f.MakeWindowAssociation(window, DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES);
            Ok(Chain { chain, size })
        }
    }
    pub fn show(&self, g: &Gpu, name: &str, now: &Now, picture: Option<&ID3D11ShaderResourceView>) -> Result<()> {
        unsafe {
            let back: ID3D11Texture2D = self.chain.GetBuffer(0)?;
            let mut v = None;
            g.dev.CreateRenderTargetView(&back, None, Some(&mut v))?;
            g.draw(&v.ok_or(Error::from(E_FAIL))?, self.size, name, now, picture)?;
            // Our own clock says when, so there is nothing to wait for here.
            self.chain.Present(0, DXGI_PRESENT(0)).ok()
        }
    }
}
