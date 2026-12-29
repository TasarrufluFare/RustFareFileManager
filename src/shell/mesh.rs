//! Akan pencerenin ekran kartında çizimi: tek görüntü, tek yüzey, ekran yenilemesine kilitli (ADR 0048).

use windows::core::{Interface, Result, PCSTR};
use windows::Win32::Foundation::{HMODULE, HWND, RECT};
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::*;

/// Köşe: x, y (−1…1), u, v, saydamlık
type Vertex = [f32; 5];
const MAX: usize = 1024;

/// Ekrandan alınmış görüntü. Çevresinde bir piksel saydam kenar vardır: eğik kenarlar tırtıklı görünmez.
pub struct Photo {
    w: u32,
    h: u32,
    px: Vec<u32>,
}

impl Photo {
    pub fn take(r: &RECT) -> Option<Self> {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        unsafe {
            let i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let b = CreateDIBSection(None, &i, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            let screen = GetDC(None);
            let m = CreateCompatibleDC(Some(screen));
            let old = SelectObject(m, b.into());
            let ok = BitBlt(m, 0, 0, w, h, Some(screen), r.left, r.top, SRCCOPY).is_ok();
            let _ = GdiFlush();
            let p = ok.then(|| Self::framed(w as u32, h as u32, std::slice::from_raw_parts(bits as *const u32, (w * h) as usize)));
            SelectObject(m, old);
            let _ = DeleteDC(m);
            ReleaseDC(None, screen);
            let _ = DeleteObject(b.into());
            p
        }
    }

    fn framed(w: u32, h: u32, src: &[u32]) -> Self {
        let full = w as usize + 2;
        let mut px = vec![0; full * (h as usize + 2)];
        for (row, out) in src.chunks_exact(w as usize).zip(px.chunks_exact_mut(full).skip(1)) {
            for (o, s) in out[1..].iter_mut().zip(row) {
                *o = s | 0xFF00_0000;
            }
        }
        Self { w: w + 2, h: h + 2, px }
    }
}

/// Ekran kartındaki görüntü, küçülürken titremesin diye küçük kopyalarıyla.
#[derive(Clone)]
pub struct Image(ID3D11ShaderResourceView);

pub struct Gpu {
    dev: ID3D11Device,
    ctx: ID3D11DeviceContext,
    dcomp: IDCompositionDevice,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    layout: ID3D11InputLayout,
    corners: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    raster: ID3D11RasterizerState,
}

impl Gpu {
    pub fn new() -> Result<Self> {
        Self::with(D3D_DRIVER_TYPE_HARDWARE)
    }

    fn with(kind: D3D_DRIVER_TYPE) -> Result<Self> {
        let vs_code = include_bytes!("../../assets/flow_vs.cso");
        unsafe {
            let (mut dev, mut ctx) = (None, None);
            D3D11CreateDevice(None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, Some(&[D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_0]), D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))?;
            let (dev, ctx) = (dev.unwrap(), ctx.unwrap());
            let dxgi: IDXGIDevice1 = dev.cast()?;
            // Sırada bekleyen kare olmasın: her kare çizildiği andaki yeri gösterir.
            dxgi.SetMaximumFrameLatency(1)?;
            let (mut vs, mut ps, mut layout, mut corners, mut sampler, mut raster) = (None, None, None, None, None, None);
            dev.CreateVertexShader(vs_code, None, Some(&mut vs))?;
            dev.CreatePixelShader(include_bytes!("../../assets/flow_ps.cso"), None, Some(&mut ps))?;
            let part = |name: &'static [u8], format, at| D3D11_INPUT_ELEMENT_DESC { SemanticName: PCSTR(name.as_ptr()), Format: format, AlignedByteOffset: at, InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA, ..Default::default() };
            dev.CreateInputLayout(&[part(b"POSITION\0", DXGI_FORMAT_R32G32_FLOAT, 0), part(b"TEXCOORD\0", DXGI_FORMAT_R32G32B32_FLOAT, 8)], vs_code, Some(&mut layout))?;
            dev.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: (MAX * size_of::<Vertex>()) as u32, Usage: D3D11_USAGE_DYNAMIC, BindFlags: D3D11_BIND_VERTEX_BUFFER.0 as u32, CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32, ..Default::default() }, None, Some(&mut corners))?;
            let clamp = D3D11_TEXTURE_ADDRESS_CLAMP;
            dev.CreateSamplerState(&D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_ANISOTROPIC, AddressU: clamp, AddressV: clamp, AddressW: clamp, MaxAnisotropy: 8, ComparisonFunc: D3D11_COMPARISON_NEVER, MaxLOD: f32::MAX, ..Default::default() }, Some(&mut sampler))?;
            dev.CreateRasterizerState(&D3D11_RASTERIZER_DESC { FillMode: D3D11_FILL_SOLID, CullMode: D3D11_CULL_NONE, DepthClipEnable: true.into(), ..Default::default() }, Some(&mut raster))?;
            let dcomp = DCompositionCreateDevice(&dxgi)?;
            Ok(Self { dev, ctx, dcomp, vs: vs.unwrap(), ps: ps.unwrap(), layout: layout.unwrap(), corners: corners.unwrap(), sampler: sampler.unwrap(), raster: raster.unwrap() })
        }
    }

    /// Ekran kartı sıfırlandı mı (sürücü güncellemesi, uyku)?
    pub fn lost(&self) -> bool {
        unsafe { self.dev.GetDeviceRemovedReason() }.is_err()
    }

    pub fn image(&self, p: Photo) -> Result<Image> {
        unsafe {
            let d = D3D11_TEXTURE2D_DESC {
                Width: p.w,
                Height: p.h,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                ArraySize: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
                MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
                ..Default::default()
            };
            let (mut t, mut v) = (None, None);
            self.dev.CreateTexture2D(&d, None, Some(&mut t))?;
            let t = t.unwrap();
            self.ctx.UpdateSubresource(&t, 0, None, p.px.as_ptr().cast(), p.w * 4, 0);
            self.dev.CreateShaderResourceView(&t, None, Some(&mut v))?;
            let v = v.unwrap();
            self.ctx.GenerateMips(&v);
            Ok(Image(v))
        }
    }

    pub fn screen(&self, hwnd: HWND, w: u32, h: u32, image: &Image) -> Result<Screen> {
        unsafe {
            let factory: IDXGIFactory2 = self.dev.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
            let chain = factory.CreateSwapChainForComposition(
                &self.dev,
                &DXGI_SWAP_CHAIN_DESC1 {
                    Width: w,
                    Height: h,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    Scaling: DXGI_SCALING_STRETCH,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                    ..Default::default()
                },
                None,
            )?;
            let mut to = None;
            self.dev.CreateRenderTargetView(&chain.GetBuffer::<ID3D11Texture2D>(0)?, None, Some(&mut to))?;
            let target = self.dcomp.CreateTargetForHwnd(hwnd, true)?;
            let visual = self.dcomp.CreateVisual()?;
            visual.SetContent(&chain)?;
            target.SetRoot(&visual)?;
            self.dcomp.Commit()?;
            Ok(Screen { gpu: self.clone_refs(), chain, to: to.unwrap(), size: (w, h), image: image.clone(), _target: target, _visual: visual })
        }
    }

    fn clone_refs(&self) -> Self {
        Self { dev: self.dev.clone(), ctx: self.ctx.clone(), dcomp: self.dcomp.clone(), vs: self.vs.clone(), ps: self.ps.clone(), layout: self.layout.clone(), corners: self.corners.clone(), sampler: self.sampler.clone(), raster: self.raster.clone() }
    }

    /// `mesh`: art arda üçgenler oluşturan köşeler, (x, y) hedefin pikselinde.
    fn draw(&self, to: &ID3D11RenderTargetView, (w, h): (u32, u32), image: &Image, mesh: &[[f32; 4]], opacity: f32) -> Result<()> {
        let v: Vec<Vertex> = mesh.iter().take(MAX).map(|m| [m[0] / w as f32 * 2.0 - 1.0, 1.0 - m[1] / h as f32 * 2.0, m[2], m[3], opacity]).collect();
        unsafe {
            let mut at = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(&self.corners, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut at))?;
            std::ptr::copy_nonoverlapping(v.as_ptr(), at.pData.cast(), v.len());
            self.ctx.Unmap(&self.corners, 0);
            let c = &self.ctx;
            c.ClearRenderTargetView(to, &[0.0; 4]);
            c.OMSetRenderTargets(Some(&[Some(to.clone())]), None);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: w as f32, Height: h as f32, MaxDepth: 1.0, ..Default::default() }]));
            c.RSSetState(&self.raster);
            c.IASetInputLayout(&self.layout);
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            c.IASetVertexBuffers(0, 1, Some(&Some(self.corners.clone())), Some(&(size_of::<Vertex>() as u32)), Some(&0));
            c.VSSetShader(&self.vs, None);
            c.PSSetShader(&self.ps, None);
            c.PSSetShaderResources(0, Some(&[Some(image.0.clone())]));
            c.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            c.Draw(v.len() as u32, 0);
        }
        Ok(())
    }
}

/// Bir penceredeki çizim hedefi.
pub struct Screen {
    gpu: Gpu,
    chain: IDXGISwapChain1,
    to: ID3D11RenderTargetView,
    size: (u32, u32),
    image: Image,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
}

impl Screen {
    /// Bir kare çizer ve ekran yenilemesini bekler.
    pub fn show(&self, mesh: &[[f32; 4]], opacity: f32) -> bool {
        self.gpu.draw(&self.to, self.size, &self.image, mesh, opacity).is_ok() && unsafe { self.chain.Present(1, DXGI_PRESENT(0)) }.is_ok()
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// Ekrana çıkmadan bir dokuya çizer ve okur.
    pub fn render(g: &Gpu, size: (u32, u32), image: &Image, mesh: &[[f32; 4]], opacity: f32) -> Vec<u32> {
        unsafe {
            let mut d = D3D11_TEXTURE2D_DESC { Width: size.0, Height: size.1, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32, ..Default::default() };
            let (mut t, mut v, mut s) = (None, None, None);
            g.dev.CreateTexture2D(&d, None, Some(&mut t)).unwrap();
            let t = t.unwrap();
            g.dev.CreateRenderTargetView(&t, None, Some(&mut v)).unwrap();
            g.draw(&v.unwrap(), size, image, mesh, opacity).unwrap();
            (d.Usage, d.BindFlags, d.CPUAccessFlags) = (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32);
            g.dev.CreateTexture2D(&d, None, Some(&mut s)).unwrap();
            let s = s.unwrap();
            g.ctx.CopyResource(&s, &t);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            g.ctx.Map(&s, 0, D3D11_MAP_READ, 0, Some(&mut m)).unwrap();
            let out = (0..size.1).flat_map(|y| std::slice::from_raw_parts((m.pData as *const u8).add((y * m.RowPitch) as usize) as *const u32, size.0 as usize).to_vec()).collect();
            g.ctx.Unmap(&s, 0);
            out
        }
    }

    pub fn photo(w: u32, h: u32, px: impl Fn(u32, u32) -> u32) -> Photo {
        Photo::framed(w, h, &(0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| px(x, y)).collect::<Vec<_>>())
    }

    #[test]
    fn the_first_frame_is_the_window_itself() {
        // Yazılım hedefi: ekran kartı olmayan makinede de çalışır.
        let g = Gpu::with(D3D_DRIVER_TYPE_WARP).unwrap();
        let px = |x: u32, y: u32| 0xFF00_0000 | (x * 3 % 256) << 16 | (y * 5 % 256) << 8 | (x ^ y) % 256;
        let i = g.image(photo(60, 40, px)).unwrap();
        let (l, t, r, b) = (9.0, 4.0, 71.0, 46.0);
        let out = render(&g, (80, 50), &i, &[[l, t, 0.0, 0.0], [r, t, 1.0, 0.0], [l, b, 0.0, 1.0], [r, b, 1.0, 1.0]], 1.0);
        for y in 0..50 {
            for x in 0..80 {
                let inside = (10..70).contains(&x) && (5..45).contains(&y);
                let (got, want) = (out[(y * 80 + x) as usize], if inside { px(x - 10, y - 5) } else { 0 });
                assert!(got.to_le_bytes().iter().zip(want.to_le_bytes()).all(|(a, b)| a.abs_diff(b) <= 2), "{x},{y}: {got:08x} {want:08x}");
            }
        }
    }
}
