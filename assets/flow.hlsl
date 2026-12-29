// src/shell/mesh.rs içindeki gölgelendiriciler. Derlenmiş hâlleri flow_vs.cso ve flow_ps.cso (vs_4_0 / ps_4_0, O3);
// bu dosya değişirse D3DCompile ya da fxc ile yeniden derleyin.
struct V { float4 at : SV_Position; float3 uv : TEXCOORD; };
V vs(float2 p : POSITION, float3 uv : TEXCOORD) { V o; o.at = float4(p, 0, 1); o.uv = uv; return o; }
Texture2D image : register(t0);
SamplerState smooth_ : register(s0);
// Renkler önceden çarpılmıştır; uv.z saydamlıktır.
float4 ps(V i) : SV_Target { return image.Sample(smooth_, i.uv.xy) * i.uv.z; }
