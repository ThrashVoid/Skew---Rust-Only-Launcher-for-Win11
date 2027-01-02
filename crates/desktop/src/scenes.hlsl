// Everything that is drawn behind the icons. One triangle covers the screen; the rest happens for each pixel.
cbuffer Now : register(b0) {
    float4 place; // where the picture lies, as shares of the screen: left, top, width, height
    float4 look;  // brightness, contrast, saturation, hue
    float4 at;    // seconds, width by height, width and height in pixels
    float4 more;  // how often a picture is turned to the right, sharpness
};
Texture2D picture : register(t0);
SamplerState smooth_ : register(s0);

struct P { float4 pos : SV_Position; float2 uv : TEXCOORD0; };

P whole(uint i : SV_VertexID) {
    P o;
    o.uv = float2((i << 1) & 2, i & 2);
    o.pos = float4(o.uv * float2(2, -2) + float2(-1, 1), 0, 1);
    return o;
}

static const float3 GREY = float3(0.2126, 0.7152, 0.0722);

float3 graded(float3 c) {
    c = (c - 0.5) * (1 + look.y * 0.8) + 0.5 + look.x * 0.4;
    c = lerp(dot(c, GREY).xxx, c, 1 + look.z);
    if (look.w != 0) {
        // Turn around the axis of the greys.
        float a = look.w * 3.14159265, s = sin(a), k = cos(a);
        float3 n = 0.57735.xxx;
        c = c * k + cross(n, c) * s + n * dot(n, c) * (1 - k);
    }
    return saturate(c);
}

float hash(float2 p) {
    float3 q = frac(p.xyx * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return frac((q.x + q.y) * q.z);
}
// Dark, slow gradients show steps without this.
float4 done(float3 c, P p) {
    float n = hash(p.pos.xy + 0.5) + hash(p.pos.xy + 71.5) - 1;
    return float4(graded(c) + n / 255.0, 1);
}

// What the picture has at a place that is given as shares of where it lies.
float3 taken(float2 uv) {
    if (more.x > 2.5) uv = float2(1 - uv.y, uv.x);
    else if (more.x > 1.5) uv = 1 - uv;
    else if (more.x > 0.5) uv = float2(uv.y, 1 - uv.x);
    return picture.SampleLevel(smooth_, uv, 0).rgb;
}
float4 frame(P p) : SV_Target {
    float2 uv = (p.uv - place.xy) / place.zw;
    // Half a pixel of softness at its edge, black where it does not reach.
    float2 in_ = step(0, uv) * step(uv, 1);
    float3 c = taken(uv);
    if (more.y != 0) {
        // Away from what lies around it, or towards it.
        float2 d = (more.y < 0 ? 2 : 1) / (at.zw * place.zw);
        float3 b = taken(uv + d * float2(-1, -1)) + taken(uv + d * float2(0, -1)) + taken(uv + d * float2(1, -1)) + taken(uv + d * float2(-1, 0))
            + taken(uv + d * float2(1, 0)) + taken(uv + d * float2(-1, 1)) + taken(uv + d * float2(0, 1)) + taken(uv + d * float2(1, 1));
        c = saturate(c + (c - b / 8) * more.y * (more.y > 0 ? 1.6 : 1));
    }
    return float4(graded(c) * in_.x * in_.y, 1);
}

// Leaning sheets that slide over each other, each lit along its edge.
float4 folds(P p) : SV_Target {
    float t = at.x * 0.05, aspect = at.y;
    float x = (p.uv.x - 0.5) * aspect + (0.5 - p.uv.y) * -0.34, y = p.uv.y;
    float3 c = lerp(float3(0.055, 0.045, 0.11), float3(0.10, 0.06, 0.16), 1 - y);
    static const float3 INK[7] = {
        float3(0.13, 0.08, 0.24), float3(0.22, 0.10, 0.34), float3(0.40, 0.14, 0.40), float3(0.66, 0.21, 0.40),
        float3(0.90, 0.36, 0.38), float3(0.98, 0.56, 0.44), float3(1.00, 0.76, 0.60)
    };
    for (int i = 0; i < 7; i++) {
        float n = i;
        float edge = (-0.42 + n * 0.165) * aspect + 0.10 * sin(t * (1.0 + n * 0.17) + n * 1.9) + 0.045 * sin(y * (1.7 + 0.3 * n) + t * 1.7 + n * 2.3);
        float d = x - edge;
        float soft = 1.4 / at.w;
        // Its shadow on what lies below.
        c *= 1 - 0.42 * exp(min(d, 0) * (7.0 + n)) * step(d, 0);
        float light = exp(-max(d, 0) * 3.4), rim = exp(-max(d, 0) * 90);
        float3 sheet = INK[i] * (0.36 + 0.64 * light) * (1.06 - 0.42 * y) + rim * 0.16 * INK[i];
        c = lerp(c, sheet, smoothstep(-soft, soft, d));
    }
    return done(c, p);
}

float wave(float x, float seed) {
    float v = 0, a = 0.5, f = 1;
    for (int i = 0; i < 5; i++) {
        float k = floor(x * f), s = frac(x * f);
        s = s * s * (3 - 2 * s);
        v += a * lerp(hash(float2(k, seed + i)), hash(float2(k + 1, seed + i)), s);
        a *= 0.47; f *= 2.07;
    }
    return v;
}

// Ranges of hills in the last light, the near ones passing faster.
float4 ridges(P p) : SV_Target {
    float t = at.x, y = p.uv.y, x = p.uv.x * at.y;
    float3 c = lerp(float3(0.05, 0.08, 0.19), float3(0.42, 0.28, 0.42), smoothstep(0.0, 0.55, y));
    c = lerp(c, float3(0.98, 0.62, 0.45), smoothstep(0.30, 0.72, y) * 0.85);
    float2 sun = float2(at.y * 0.68, 0.47);
    float d = length(float2(x, y) - sun);
    c += float3(1.0, 0.62, 0.36) * (0.34 * exp(-d * 5.0) + 0.75 * smoothstep(0.062, 0.058, d));
    // Stars, where it is dark enough.
    float2 g = float2(x, y) * 46;
    float2 cell = floor(g);
    float h = hash(cell);
    float2 off = float2(hash(cell + 3.1), hash(cell + 7.7)) * 0.7 + 0.15;
    float star = step(0.90, h) * smoothstep(0.07, 0.0, length(frac(g) - off)) * (0.6 + 0.4 * sin(t * (0.4 + h) + h * 40));
    c += star * smoothstep(0.34, 0.02, y);
    for (int i = 0; i < 6; i++) {
        float n = i / 5.0;
        float top = 0.50 + 0.085 * i - (0.20 - 0.05 * n) * (wave(x * (1.1 + n * 0.8) + t * (0.004 + 0.014 * n * n) + i * 17.3, i * 9.0) - 0.45);
        float3 hill = lerp(float3(0.62, 0.38, 0.46), float3(0.045, 0.045, 0.10), pow(n, 0.62));
        // Mist gathers at the foot of each.
        hill = lerp(hill, lerp(float3(0.93, 0.58, 0.47), float3(0.16, 0.12, 0.22), n), saturate((y - top) * (3.2 - 1.5 * n)) * 0.55);
        c = lerp(c, hill, smoothstep(-1.2 / at.w, 1.2 / at.w, y - top));
    }
    return done(c, p);
}

// A quiet evening with snow at five distances.
float4 snow(P p) : SV_Target {
    float t = at.x, y = p.uv.y;
    float2 q = float2(p.uv.x * at.y, y);
    float3 c = lerp(float3(0.025, 0.045, 0.10), float3(0.16, 0.25, 0.40), pow(y, 1.4));
    c += float3(0.40, 0.50, 0.66) * 0.30 * exp(-length((q - float2(at.y * 0.30, 0.16)) * float2(0.8, 1)) * 2.4);
    float ground = 0.90 - 0.05 * wave(q.x * 0.9 + 4.0, 3.0);
    float back = 0.84 - 0.07 * wave(q.x * 0.7 + 9.0, 8.0);
    c = lerp(c, float3(0.24, 0.34, 0.50) * (1.05 - (y - back) * 1.6), smoothstep(-0.004, 0.004, y - back));
    c = lerp(c, float3(0.42, 0.54, 0.70) * (1.08 - (y - ground) * 2.2), smoothstep(-0.003, 0.003, y - ground));
    for (int i = 0; i < 5; i++) {
        float n = i;
        float size = 26.0 / (1 + n * 0.85);
        float2 g = q * size;
        g.y -= t * (0.30 + 0.17 * n);
        g.x += 0.5 * sin(t * 0.16 + n * 2.1) + 0.05 * n * t;
        float2 cell = floor(g);
        float h = hash(cell + n * 31.7);
        float2 at_ = 0.5 + 0.30 * float2(sin(h * 40 + t * (0.3 + h * 0.5)), cos(h * 70));
        float r = 0.045 + 0.075 * frac(h * 13.7);
        float d = length(frac(g) - at_);
        // The near ones are out of focus.
        float soft = 0.03 + 0.030 * n;
        c += step(0.52 + 0.07 * n, h) * smoothstep(r + soft, r - soft * 0.4, d) * (0.50 - 0.085 * n) * float3(0.86, 0.93, 1.0);
    }
    return done(c, p);
}

float2 turn(float2 p, float a) {
    float s = sin(a), c = cos(a);
    return float2(p.x * c - p.y * s, p.x * s + p.y * c);
}
// Colour that spreads in dark water.
float4 ink(P p) : SV_Target {
    float t = at.x * 0.045;
    float2 q = (p.uv - 0.5) * float2(at.y, 1) * 2.6 + float2(1.3, 0.4);
    float2 w = q;
    float sum = 0;
    for (int i = 0; i < 6; i++) {
        w = turn(w, 0.75);
        w += 0.85 * sin(w.yx * (1.05 + 0.27 * i) + float2(t * 1.3 + i, t + i * 1.7)) / (1 + 0.32 * i);
        sum += sin(w.x + w.y * 0.6) / (1.5 + i);
    }
    float a = 0.5 + 0.5 * sin(sum * 2.1 + w.x * 0.7), b = 0.5 + 0.5 * sin(w.y * 1.15 + sum);
    float3 c = lerp(float3(0.012, 0.04, 0.075), float3(0.03, 0.27, 0.34), a * a);
    c = lerp(c, float3(0.20, 0.72, 0.64), pow(a * b, 2.0) * 0.9);
    c += float3(0.95, 0.52, 0.32) * pow(saturate(b * (1 - a)), 3.5) * 0.85;
    c *= 1 - 0.28 * dot(p.uv - 0.5, p.uv - 0.5) * 2;
    return done(c, p);
}
