// A picture as the console's home screen takes it: one level of BC7 in a DX10 DDS (docs/ps5.md, "Artwork").
//   g++ -O3 -march=native -fopenmp dds.cpp -o dds && ./dds in.ppm out.dds
// Only mode 6 is written, one line of sixteen colours a block, which is what a picture without clear parts needs.
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <vector>

static const int WEIGHTS[16] = {0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64};

struct Bits {
    uint8_t *out;
    int at = 0;
    void put(uint32_t value, int count) {
        for (int i = 0; i < count; i++, at++) out[at >> 3] |= uint8_t((value >> i & 1) << (at & 7));
    }
};

struct Line { int end[2][3]; int index[16]; float error; };

// The sixteen pixels on the line between two colours, each in 7 bits and a last one that is set, as opaque needs.
static Line place(const float px[16][3], const float ends[2][3]) {
    Line line{};
    int palette[16][3];
    for (int e = 0; e < 2; e++)
        for (int c = 0; c < 3; c++) line.end[e][c] = std::clamp(int(std::lround((ends[e][c] - 1) / 2)), 0, 127);
    for (int i = 0; i < 16; i++)
        for (int c = 0; c < 3; c++)
            palette[i][c] = ((64 - WEIGHTS[i]) * (line.end[0][c] * 2 + 1) + WEIGHTS[i] * (line.end[1][c] * 2 + 1) + 32) >> 6;
    for (int p = 0; p < 16; p++) {
        float best = 1e30f;
        for (int i = 0; i < 16; i++) {
            float sum = 0;
            for (int c = 0; c < 3; c++) sum += (px[p][c] - palette[i][c]) * (px[p][c] - palette[i][c]);
            if (sum < best) best = sum, line.index[p] = i;
        }
        line.error += best;
    }
    return line;
}

static void block(const float px[16][3], uint8_t out[16]) {
    float mean[3] = {}, spread[3][3] = {}, axis[3] = {1, 1, 1};
    for (int p = 0; p < 16; p++) for (int c = 0; c < 3; c++) mean[c] += px[p][c] / 16;
    for (int p = 0; p < 16; p++)
        for (int a = 0; a < 3; a++) for (int b = 0; b < 3; b++) spread[a][b] += (px[p][a] - mean[a]) * (px[p][b] - mean[b]);
    for (int i = 0; i < 8; i++) {
        float next[3] = {}, size = 0;
        for (int a = 0; a < 3; a++) for (int b = 0; b < 3; b++) next[a] += spread[a][b] * axis[b];
        for (float n : next) size += n * n;
        if (size < 1e-9f) break;
        for (int a = 0; a < 3; a++) axis[a] = next[a] / std::sqrt(size);
    }
    float low = 1e30f, high = -1e30f, size = 0;
    for (float a : axis) size += a * a;
    for (int p = 0; p < 16; p++) {
        float along = 0;
        for (int c = 0; c < 3; c++) along += (px[p][c] - mean[c]) * axis[c] / size;
        low = std::min(low, along), high = std::max(high, along);
    }
    float ends[2][3];
    for (int c = 0; c < 3; c++) ends[0][c] = mean[c] + axis[c] * low, ends[1][c] = mean[c] + axis[c] * high;
    Line best = place(px, ends);
    // The ends that suit the chosen places best, twice.
    for (int turn = 0; turn < 2; turn++) {
        float aa = 0, ab = 0, bb = 0, x[2][3] = {};
        for (int p = 0; p < 16; p++) {
            float b = WEIGHTS[best.index[p]] / 64.f, a = 1 - b;
            aa += a * a, ab += a * b, bb += b * b;
            for (int c = 0; c < 3; c++) x[0][c] += a * px[p][c], x[1][c] += b * px[p][c];
        }
        float det = aa * bb - ab * ab;
        if (std::fabs(det) < 1e-6f) break;
        for (int c = 0; c < 3; c++) {
            ends[0][c] = std::clamp((x[0][c] * bb - x[1][c] * ab) / det, 0.f, 255.f);
            ends[1][c] = std::clamp((x[1][c] * aa - x[0][c] * ab) / det, 0.f, 255.f);
        }
        Line other = place(px, ends);
        if (other.error >= best.error) break;
        best = other;
    }
    // The first pixel's place has its top bit clear: it isn't written.
    if (best.index[0] >= 8) {
        for (int c = 0; c < 3; c++) std::swap(best.end[0][c], best.end[1][c]);
        for (int &i : best.index) i = 15 - i;
    }
    std::fill(out, out + 16, 0);
    Bits bits{out};
    bits.put(1 << 6, 7);
    for (int c = 0; c < 3; c++) for (int e = 0; e < 2; e++) bits.put(best.end[e][c], 7);
    bits.put(127, 7), bits.put(127, 7), bits.put(1, 1), bits.put(1, 1);
    for (int p = 0; p < 16; p++) bits.put(best.index[p], p ? 4 : 3);
}

int main(int argc, char **argv) {
    FILE *in = argc == 3 ? fopen(argv[1], "rb") : nullptr;
    int w = 0, h = 0;
    if (!in || fscanf(in, "P6 %d %d 255", &w, &h) != 2 || w <= 0 || h <= 0 || w > 8192 || h > 8192 || w % 4 || h % 4)
        return fprintf(stderr, "dds IN.ppm OUT.dds, sides a multiple of 4\n"), 1;
    fgetc(in);
    std::vector<uint8_t> px(size_t(w) * h * 3), out(size_t(w) * h);
    if (fread(px.data(), 1, px.size(), in) != px.size()) return fprintf(stderr, "cut short\n"), 1;
    fclose(in);
#pragma omp parallel for
    for (int y = 0; y < h / 4; y++)
        for (int x = 0; x < w / 4; x++) {
            float b[16][3];
            for (int p = 0; p < 16; p++)
                for (int c = 0; c < 3; c++) b[p][c] = px[((size_t(y) * 4 + p / 4) * w + x * 4 + p % 4) * 3 + c];
            block(b, &out[(size_t(y) * (w / 4) + x) * 16]);
        }
    // Caps, height, width, format, levels, linear size; one level, "DX10"; a texture; BC7, 2D, one, straight alpha.
    uint32_t head[37] = {0x20534444, 124, 0xA1007, uint32_t(h), uint32_t(w), uint32_t(out.size()), 1, 1};
    head[19] = 32, head[20] = 4, head[21] = 0x30315844, head[27] = 0x1000;
    head[32] = 98, head[33] = 3, head[34] = 0, head[35] = 1, head[36] = 1;
    FILE *file = fopen(argv[2], "wb");
    if (!file) return perror(argv[2]), 1;
    fwrite(head, 4, 37, file);
    fwrite(out.data(), 1, out.size(), file);
    return fclose(file) != 0;
}
