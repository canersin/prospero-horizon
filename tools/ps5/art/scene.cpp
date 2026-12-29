// Draws the title's own landscape, the background on the console's home screen and behind the launcher
// (docs/ps5.md, "Artwork"). Every shape and colour here is made by this file: nothing is Minecraft's.
//   g++ -O3 -march=native -ffast-math -fopenmp scene.cpp -o scene && ./scene WIDTH HEIGHT SAMPLES out.ppm [icon]
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <vector>

struct V {
    float x, y, z;
    V operator+(V o) const { return {x + o.x, y + o.y, z + o.z}; }
    V operator-(V o) const { return {x - o.x, y - o.y, z - o.z}; }
    V operator*(V o) const { return {x * o.x, y * o.y, z * o.z}; }
    V operator*(float s) const { return {x * s, y * s, z * s}; }
};
static float dot(V a, V b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V norm(V a) { return a * (1 / std::sqrt(dot(a, a))); }
static V cross(V a, V b) { return {a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
static V mix(V a, V b, float t) { return a * (1 - t) + b * t; }
static float step(float a, float b, float x) {
    float t = std::clamp((x - a) / (b - a), 0.f, 1.f);
    return t * t * (3 - 2 * t);
}

static uint32_t hash(int x, int y, int z = 0, int w = 0) {
    uint32_t h = uint32_t(x) * 374761393u + uint32_t(y) * 668265263u + uint32_t(z) * 2147483647u + uint32_t(w) * 1274126177u;
    h = (h ^ (h >> 13)) * 1274126177u;
    h = (h ^ (h >> 16)) * 2246822519u;
    return h ^ (h >> 15);
}
static float rnd(int x, int y, int z = 0, int w = 0) { return hash(x, y, z, w) / 4294967296.f; }
static float noise(float x, float y, int seed) {
    int i = int(std::floor(x)), j = int(std::floor(y));
    float u = x - i, v = y - j;
    u = u * u * (3 - 2 * u), v = v * v * (3 - 2 * v);
    auto at = [&](int a, int b) { return rnd(i + a, j + b, seed); };
    return (at(0, 0) * (1 - u) + at(1, 0) * u) * (1 - v) + (at(0, 1) * (1 - u) + at(1, 1) * u) * v;
}
static float fractal(float x, float y, int seed, int octaves) {
    float sum = 0, all = 0, size = 1;
    for (int o = 0; o < octaves; o++, size *= .5f, x *= 2, y *= 2) sum += size * noise(x, y, seed + o), all += size;
    return sum / all;
}

enum Block : uint8_t { AIR, GRASS, DIRT, STONE, SNOW, SAND, LOG, LEAVES, PINE, PLANK, ROOF, LAMP, CLOUD, FLOWER, BLOSSOM };
constexpr int W = 640, H = 176, D = 768, SEA = 30;
static std::vector<uint8_t> world(size_t(W) * H * D);
static uint8_t &at(int x, int y, int z) { return world[(size_t(z) * H + y) * W + x]; }
static bool in(int x, int y, int z) { return x >= 0 && y >= 0 && z >= 0 && x < W && y < H && z < D; }
static void put(int x, int y, int z, Block b, bool over = true) {
    if (in(x, y, z) && (over || !at(x, y, z))) at(x, y, z) = b;
}
static int ground[D][W];

static void tree(int x, int z, int kind) {
    int y = ground[z][x] + 1, tall = 5 + hash(x, z, 5) % 3;
    if (kind == 1) { // a pine
        tall += 4;
        for (int i = 2; i <= tall + 1; i++) {
            int r = i > tall ? 0 : std::min(3, (tall - i) / 2 + ((tall - i) & 1));
            for (int a = -r; a <= r; a++)
                for (int b = -r; b <= r; b++)
                    if (std::abs(a) + std::abs(b) <= r + (r > 1)) put(x + a, y + i, z + b, PINE, false);
        }
    } else {
        for (int a = -3; a <= 3; a++)
            for (int b = -3; b <= 3; b++)
                for (int c = -2; c <= 3; c++)
                    if (a * a + b * b + c * c * 1.6f + rnd(x + a, z + b, c) * 3 < 11)
                        put(x + a, y + tall + c, z + b, kind == 2 ? BLOSSOM : LEAVES, false);
    }
    for (int i = 0; i < tall; i++) put(x, y + i, z, LOG);
}

static void build() {
    for (int z = 0; z < D; z++)
        for (int x = 0; x < W; x++) {
            // A lake in front, its shore nearer on the right, then hills and a range far behind.
            float shore = 118 - 74 * step(330, 470, x) + 36 * step(230, 60, x) + 26 * (fractal(x * .02f, z * .02f, 3, 3) - .5f);
            float land = step(shore - 6, shore + 60, z);
            float hills = 7 + 26 * fractal(x * .012f, z * .012f, 11, 5) + 20 * step(420, 600, x) * step(300, 60, z);
            float peak = std::pow(1 - std::fabs(2 * fractal(x * .0062f, z * .0062f, 40, 5) - 1), 2.2f);
            float range = step(300, 560, z) * (22 + 118 * peak) * (.55f + .45f * step(180, 420, std::fabs(x - 250.f) + 160));
            float h = SEA - 7 + land * (hills + range);
            // An island, where the house is.
            float ix = (x - 398) / 40.f, iz = (z - 78) / 25.f, far = std::sqrt(ix * ix + iz * iz) + .25f * (noise(x * .08f, z * .08f, 9) - .5f);
            h = std::max(h, SEA - 7 + 15 * step(1.15f, .35f, far));
            int top = std::clamp(int(h), 1, H - 24);
            ground[z][x] = top;
            float cold = top + 10 * (noise(x * .06f, z * .06f, 77) - .5f);
            for (int y = 0; y <= top; y++) {
                Block b = STONE;
                if (cold > 88) b = y > top - 3 ? SNOW : STONE;
                else if (cold > 66) b = STONE;
                else if (top <= SEA + 1) b = y > top - 3 ? SAND : STONE;
                else b = y == top ? GRASS : y > top - 4 ? DIRT : STONE;
                at(x, y, z) = b;
            }
        }
    // The house on the island, its windows lit, and a lamp at the water.
    int hx = 392, hz = 74, hy = 0;
    for (int a = 0; a < 13; a++)
        for (int b = 0; b < 10; b++) hy = std::max(hy, ground[hz + b][hx + a]);
    for (int a = -1; a < 14; a++)
        for (int b = -1; b < 11; b++)
            for (int y = ground[hz + b][hx + a]; y <= hy; y++) put(hx + a, y, hz + b, y == hy ? PLANK : STONE);
    for (int y = 1; y <= 6; y++)
        for (int a = 0; a < 13; a++)
            for (int b = 0; b < 10; b++) {
                bool edge = a == 0 || b == 0 || a == 12 || b == 9;
                if (!edge) { put(hx + a, hy + y, hz + b, AIR); continue; }
                bool post = (a == 0 || a == 12) && (b == 0 || b == 9);
                bool window = !post && y >= 3 && y <= 4 && ((b == 0 && (a == 2 || a == 3 || a == 9 || a == 10)) || (a == 0 && (b == 3 || b == 4 || b == 6)));
                bool door = b == 0 && a >= 6 && a <= 7 && y <= 4;
                put(hx + a, hy + y, hz + b, window ? LAMP : post || door ? LOG : PLANK);
            }
    for (int i = 0; i <= 6; i++)
        for (int a = -1; a < 14; a++)
            for (int side : {-1 + i, 10 - i}) {
                put(hx + a, hy + 6 + i, hz + side, ROOF);
                if (a == 0 || a == 12) for (int b = i; b <= 9 - i; b++) put(hx + a, hy + 6 + i, hz + b, PLANK, false);
            }
    for (int y = 0; y < 5; y++) put(hx + 10, hy + 11 + y, hz + 6, STONE);
    // A pier with lamps.
    for (int z = 38; z < hz; z++)
        for (int a = 6; a <= 8; a++) {
            if (ground[z][hx + a] <= SEA + 1) put(hx + a, SEA + 2, z, PLANK);
            if (z % 6 == 0 && a != 7 && ground[z][hx + a] < SEA)
                for (int y = SEA - 6; y < SEA + 2; y++) put(hx + a, y, z, LOG);
        }
    for (int z : {38, 50})
        for (int a : {5, 9}) {
            for (int y = SEA - 5; y <= SEA + 4; y++) put(hx + a, y, z, LOG);
            put(hx + a, SEA + 5, z, LAMP);
        }
    for (int z = 4; z < D - 4; z++)
        for (int x = 4; x < W - 4; x++) {
            int top = ground[z][x];
            if (at(x, top, z) != GRASS || top <= SEA + 1) continue;
            bool near_house = x > hx - 6 && x < hx + 18 && z > hz - 22 && z < hz + 15;
            float wood = fractal(x * .03f, z * .03f, 90, 3);
            float r = rnd(x, z, 1);
            bool island = z < 112 && x > 340 && x < 450;
            if (!near_house && r < (island ? .02f : wood > .5f ? .035f : .004f)) {
                bool room = true;
                for (int a = -2; a <= 2 && room; a++)
                    for (int b = -2; b <= 2; b++) room &= at(x + a, std::min(H - 1, ground[z + b][x + a] + 2), z + b) != LOG;
                if (room) tree(x, z, island ? (hash(x, z, 8) % 3 ? 2 : 0) : top > SEA + 22 || hash(x, z, 8) % 3 ? 1 : 0);
            } else if (z < 170 && r > .93f)
                put(x, top + 1, z, FLOWER, false);
        }
    // Clouds in flat pieces.
    for (int z = 0; z < D; z++)
        for (int x = 0; x < W; x++) {
            float c = fractal((x / 9) * .16f, (z / 9) * .13f, 200, 3);
            if (z > 200 && c > .60f) for (int y = 0; y < 3; y++) put(x, 158 + y, z, CLOUD, false);
        }
}

static const V SUN = norm({-.17f, .125f, 1.f});
static const V GLOW = {5.2f, 2.35f, 1.05f};

static V sky(V d, bool sun) {
    float up = std::max(d.y, 0.f), to = std::max(dot(d, SUN), 0.f);
    V c = mix({1.05f, .46f, .38f}, {.40f, .22f, .50f}, step(0, .20f, up));
    c = mix(c, {.075f, .070f, .235f}, step(.10f, .62f, up));
    float side = std::pow(to, 6.f) * (1 - step(0, .55f, up));
    c = c + V{.95f, .42f, .12f} * side + V{1.5f, .8f, .35f} * (std::pow(to, 60.f) * .5f);
    if (sun) {
        // Square, as everything here.
        V r = norm(cross({0, 1, 0}, SUN)), u = cross(SUN, r);
        float a = std::fabs(dot(d, r)), b = std::fabs(dot(d, u));
        if (to > .5f && std::max(a, b) < .034f) c = {9, 5.6f, 2.9f};
        float size = 260;
        int i = int(std::floor(d.x / (1 + d.y) * size)), j = int(std::floor(d.z / (1 + d.y) * size));
        float s = rnd(i, j, 321);
        if (s > .9965f) c = c + V{.9f, .88f, 1.f} * (step(.16f, .5f, up) * (.25f + 1.1f * rnd(i, j, 322)));
    }
    return c;
}

struct Hit { float t; int x, y, z; V n; uint8_t block; };
// Through the blocks one at a time; the water is a plane.
static bool trace(V o, V d, float most, Hit &h) {
    float t0 = 0, t1 = most;
    const float lo[3] = {0, 0, 0}, hi[3] = {W, H, D};
    const float O[3] = {o.x, o.y, o.z}, R[3] = {d.x, d.y, d.z};
    for (int i = 0; i < 3; i++) {
        float inv = 1 / (std::fabs(R[i]) < 1e-7f ? 1e-7f : R[i]), a = (lo[i] - O[i]) * inv, b = (hi[i] - O[i]) * inv;
        t0 = std::max(t0, std::min(a, b)), t1 = std::min(t1, std::max(a, b));
    }
    if (t0 >= t1) return false;
    int p[3], s[3], axis = -1;
    float next[3], delta[3], t = t0;
    for (int i = 0; i < 3; i++) {
        float at0 = O[i] + R[i] * (t0 + 1e-4f);
        p[i] = std::clamp(int(std::floor(at0)), 0, int(hi[i]) - 1);
        s[i] = R[i] > 0 ? 1 : -1;
        delta[i] = std::fabs(R[i]) < 1e-7f ? 1e30f : std::fabs(1 / R[i]);
        next[i] = std::fabs(R[i]) < 1e-7f ? 1e30f : (p[i] + (R[i] > 0) - O[i]) / R[i];
    }
    while (t < t1) {
        uint8_t b = at(p[0], p[1], p[2]);
        if (b && axis >= 0) {
            float n[3] = {0, 0, 0};
            n[axis] = float(-s[axis]);
            h = {t, p[0], p[1], p[2], {n[0], n[1], n[2]}, b};
            return true;
        }
        axis = next[0] < next[1] ? (next[0] < next[2] ? 0 : 2) : (next[1] < next[2] ? 1 : 2);
        t = next[axis], next[axis] += delta[axis], p[axis] += s[axis];
        if (p[axis] < 0 || p[axis] >= int(hi[axis])) return false;
    }
    return false;
}

static V colour(const Hit &h, V p) {
    static const V base[] = {{0, 0, 0}, {.17f, .34f, .13f}, {.27f, .17f, .11f}, {.29f, .29f, .33f}, {.82f, .85f, .95f}, {.62f, .52f, .36f},
                             {.21f, .14f, .09f}, {.13f, .29f, .10f}, {.07f, .19f, .13f}, {.46f, .30f, .17f}, {.23f, .12f, .20f}, {1, 1, 1},
                             {.9f, .86f, .92f}, {.60f, .28f, .62f}, {.72f, .34f, .50f}};
    V c = base[h.block];
    if (h.block == GRASS && h.n.y < .5f) c = base[DIRT];
    // Eight squares a side, each a little lighter or darker.
    float u = h.n.x ? p.z : p.x, v = h.n.y ? p.z : p.y;
    int a = int(std::floor(u * 8)), b = int(std::floor(v * 8));
    float fine = rnd(a, b, h.block + 50 * int(h.n.y)), whole = rnd(h.x, h.y, h.z, 7);
    if (h.block == GRASS && h.n.y < .5f && v - std::floor(v) > .70f + .12f * rnd(a, 0, h.y)) c = base[GRASS];
    if (h.block == PLANK && (b & 3) == 0) c = c * .72f;
    if (h.block == LEAVES || h.block == PINE || h.block == BLOSSOM) fine = fine * 1.7f - .35f;
    float grain = h.block == CLOUD || h.block == SNOW ? .06f : .30f;
    return c * (1 - grain / 2 + grain * fine) * (.92f + .16f * whole);
}

struct Random {
    uint32_t s;
    float operator()() {
        s ^= s << 13, s ^= s >> 17, s ^= s << 5;
        return (s >> 8) / 16777216.f;
    }
};

static V haze(V c, V d, float t) {
    float f = 1 - std::exp(-std::max(t - 90, 0.f) / 900);
    V at = sky(norm({d.x, std::max(d.y, .02f) * .5f + .015f, d.z}), false);
    return mix(c, at * .92f, f);
}

static V light(const Hit &h, V p, Random &r, int depth);
static V see(V o, V d, Random &r, int depth) {
    Hit h;
    float water = d.y < 0 ? (SEA + .85f - o.y) / d.y : 1e30f;
    bool hit = trace(o, d, 2500, h);
    if (water > 0 && water < 1400 && (!hit || water < h.t)) {
        V p = o + d * water;
        if (depth > 1) return sky({d.x, std::fabs(d.y), d.z}, false) * .5f;
        // Ripples in squares, calmer far away.
        float cell = 3, calm = 1 / (1 + water * .006f);
        int i = int(std::floor(p.x * cell)), j = int(std::floor(p.z * cell * .5f));
        V n = norm({(rnd(i, j, 61) - .5f) * .035f * calm + (r() - .5f) * .012f, 1, (rnd(i, j, 62) - .5f) * .13f * calm + (r() - .5f) * .02f});
        V m = d - n * (2 * dot(d, n));
        m.y = std::max(m.y, .004f);
        float fresnel = .05f + .95f * std::pow(1 - std::min(1.f, std::fabs(d.y)), 5.f);
        V mirror = see(p + V{0, 1e-3f, 0}, norm(m), r, depth + 1);
        V deep = {.030f, .055f, .115f};
        return haze(mix(deep, mirror, std::min(1.f, fresnel * 1.12f + .10f)), d, water);
    }
    if (!hit) return sky(d, depth < 2);
    return haze(light(h, o + d * h.t, r, depth), d, h.t);
}
static V light(const Hit &h, V p, Random &r, int depth) {
    if (h.block == LAMP) return V{5.4f, 2.5f, .75f} * (depth ? 1.7f : .40f);
    V c = colour(h, p), from = p + h.n * 1e-3f;
    if (h.block == CLOUD) return mix(sky(norm({p.x - 320, 30, p.z}), false), {1.25f, .62f, .60f}, .55f) * (h.n.y < 0 ? .95f : 1.05f);
    V sum = {0, 0, 0};
    float facing = dot(h.n, SUN);
    if (facing > 0) {
        V to = norm(SUN + V{r() - .5f, r() - .5f, r() - .5f} * .05f);
        Hit s;
        if (!trace(from, to, 900, s)) sum = sum + GLOW * facing;
    }
    if (depth < 2) {
        float a = 6.2831853f * r(), z = 2 * r() - 1, q = std::sqrt(1 - z * z);
        V d = h.n + V{q * std::cos(a), z, q * std::sin(a)};
        if (dot(d, d) > 1e-6f) {
            d = norm(d);
            Hit s;
            if (!trace(from, d, 220, s)) sum = sum + sky({d.x, std::fabs(d.y), d.z}, false) * 1.15f;
            else sum = sum + light(s, from + d * s.t, r, depth + 1);
        }
    } else
        sum = sum + V{.16f, .12f, .24f};
    return c * sum;
}

int main(int argc, char **argv) {
    if (argc < 5) return fprintf(stderr, "scene WIDTH HEIGHT SAMPLES FILE [icon]\n"), 1;
    int w = atoi(argv[1]), h = atoi(argv[2]), samples = atoi(argv[3]);
    bool icon = argc > 5;
    build();
    V eye = icon ? V{376, 43, 14} : V{352, 43, -8}, look = icon ? V{398, 40, 78} : V{361, 47.5f, 90};
    float zoom = icon ? .46f : .60f;
    V f = norm(look - eye), right = norm(cross({0, 1, 0}, f)), up = cross(f, right);
    std::vector<uint8_t> out(size_t(w) * h * 3);
#pragma omp parallel for schedule(dynamic, 4)
    for (int y = 0; y < h; y++)
        for (int x = 0; x < w; x++) {
            Random r{hash(x, y, 99) | 1};
            V sum = {0, 0, 0};
            for (int s = 0; s < samples; s++) {
                float u = ((x + r()) * 2 - w) / h * zoom, v = (h - (y + r()) * 2) / h * zoom;
                V c = see(eye, norm(f + right * u + up * v), r, 0);
                sum = sum + V{std::min(c.x, 9.f), std::min(c.y, 9.f), std::min(c.z, 9.f)};
            }
            sum = sum * (.60f / samples);
            float c[3] = {sum.x, sum.y, sum.z};
            for (int k = 0; k < 3; k++) {
                float a = c[k];
                a = a * (2.51f * a + .03f) / (a * (2.43f * a + .59f) + .14f);
                a = std::pow(std::clamp(a, 0.f, 1.f), 1 / 2.2f);
                out[(size_t(y) * w + x) * 3 + k] = uint8_t(std::min(255.f, a * 255 + r()));
            }
        }
    FILE *file = fopen(argv[4], "wb");
    if (!file) return perror(argv[4]), 1;
    fprintf(file, "P6\n%d %d\n255\n", w, h);
    fwrite(out.data(), 1, out.size(), file);
    return fclose(file) != 0;
}
