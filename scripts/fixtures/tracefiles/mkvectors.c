// Makes the ZTR layer test vectors: the Staden io_lib (BSD licence, version 1.14.14) ENCODERS are run on synthetic data, so the
// vectors are an independent oracle for CloneBio's decoders. Output: one JSON object per line {name, encoded, decoded} (hex),
// where `decoded` is what the layers must unwrap to (it starts with the raw format byte, as a ZTR chunk's data does).
// Build: cc -I<io_lib-1.14.14> -I<io_lib-1.14.14/io_lib> mkvectors.c <io_lib>/.libs/libstaden-read.a -lz -lm -o mkvectors
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <io_lib/ztr.h>
#include <io_lib/compression.h>
static unsigned long long st = 88172645463325252ULL;
static unsigned rnd(void) { st ^= st << 13; st ^= st >> 7; st ^= st << 17; return (unsigned)(st >> 16); }
static void hex(const unsigned char *p, int n) { for (int i = 0; i < n; i++) printf("%02x", p[i]); }
static void emit(const char *name, const char *enc, int el, const char *dec, int dl) {
  printf("{\"name\":\"%s\",\"encoded\":\"", name); hex((const unsigned char *)enc, el);
  printf("\",\"decoded\":\""); hex((const unsigned char *)dec, dl); printf("\"}\n");
}
// 16-bit trace-like data with a leading [raw, pad] word
static char *wave16(int n, int amp, int *len) {
  char *b = calloc(2 * n + 2, 1); int v = 0, vel = 0;
  for (int i = 0; i < n; i++) {
    int x = (int)(amp * 0.5 * (1 + ((i / 7) % 9 - 4) / 4.0)) + (int)(rnd() % 40) - 20 + (i % 97 == 0 ? amp : 0);
    if (x < 0) x = 0; if (x > 65535) x = 65535; (void)v; (void)vel;
    b[2 + 2 * i] = x >> 8; b[3 + 2 * i] = x & 255;
  }
  *len = 2 * n + 2; return b;
}
static char *runs8(int n, int *len) {
  char *b = calloc(n + 1, 1); int i = 1;
  while (i < n) { int v = rnd() % 5 == 0 ? 0x7e : rnd() % 6; int r = 1 + rnd() % 12; while (r-- && i < n) b[i++] = v; }
  *len = n; return b;
}
#define LAYER(var, call) do { int nl; char *t = call; if (!t) { fprintf(stderr, "null at %s\n", name); exit(1);} free(var); var = t; vl = nl; } while (0)
int main(void) {
  int dl; char *w = wave16(500, 1400, &dl);
  char *e; int el;
  for (int lv = 1; lv <= 3; lv++) { char nm[40]; sprintf(nm, "delta2-level%d", lv); e = decorrelate2(w, dl, lv, &el); emit(nm, e, el, w, dl); }
  e = shrink_16to8(w, dl, &el); emit("16to8", e, el, w, dl);
  { // the layering io_lib uses for traces: delta, then 16 to 8 bits, then zlib on top
    int l1, l2, l3; char *a = decorrelate2(w, dl, 2, &l1); char *b = shrink_16to8(a, l1, &l2); char *c = zlib_huff(b, l2, 2, &l3);
    emit("zlib-16to8-delta2", c, l3, w, dl);
    char *d2 = shrink_16to8(w, dl, &l2); char *z = zlib_huff(d2, l2, 0, &l3); emit("zlib-of-16to8", z, l3, w, dl);
    char *a3 = decorrelate2(w, dl, 3, &l1); char *z3 = zlib_huff(a3, l1, 0, &l3); emit("zlib-of-delta2", z3, l3, w, dl);
  }
  e = ichebcomp(w, dl, &el); emit("icheb", e, el, w, dl);
  { char *z = zlib_huff(w, dl, 0, &el); emit("zlib-default", z, el, w, dl); z = zlib_huff(w, dl, 2, &el); emit("zlib-huffman", z, el, w, dl); }
  // (io_lib's encoder drops the last value when a stream has 4 words or fewer, so only longer ones are vectors)
  for (int n = 5; n <= 9; n++) { char nm[40]; sprintf(nm, "icheb-%dwords", n); char buf[40] = {0}; for (int i = 0; i < n; i++) { buf[2*i+2] = (i * 37 + 5) >> 8; buf[2*i+3] = (i * 37 + 5) & 255; }
    e = ichebcomp(buf, 2 * n + 2, &el); emit(nm, e, el, buf, 2 * n + 2); }
  { // full-range values to reach the overflow scaling branch
    char *b = calloc(2 * 300 + 2, 1); for (int i = 0; i < 300; i++) { int x = (i % 3 == 0) ? 65535 : (i % 3 == 1 ? 40000 : 52000 + (int)(rnd() % 9000)); b[2+2*i] = x >> 8; b[3+2*i] = x & 255; }
    e = ichebcomp(b, 602, &el); emit("icheb-fullrange", e, el, b, 602); }
  { // 32-bit
    int n = 150; char *b = calloc(4 * n + 4, 1);
    for (int i = 0; i < n; i++) { unsigned x = 65536u * (1 + i % 2) + (i * 977) % 30000 + rnd() % 300; if (i == 100) x = 0xFFFFFF00u; if (i == 101) x = 0xFFFFFFF0u; if (i == 102) x = 5; /* io_lib's shrink_32to8 mis-encodes a value whose middle bytes are 0x80 or more, so there are none */ b[4+4*i] = x >> 24; b[5+4*i] = x >> 16; b[6+4*i] = x >> 8; b[7+4*i] = x; }
    for (int lv = 1; lv <= 3; lv++) { char nm[40]; sprintf(nm, "delta4-level%d", lv); e = decorrelate4(b, 4 * n + 4, lv, &el); emit(nm, e, el, b, 4 * n + 4); }
    e = shrink_32to8(b, 4 * n + 4, &el); emit("32to8", e, el, b, 4 * n + 4); }
  { // delta1 on bytes
    int l; char *b = runs8(400, &l);
    for (int lv = 1; lv <= 3; lv++) { char nm[40]; sprintf(nm, "delta1-level%d", lv); e = decorrelate1(b, l, lv, &el); emit(nm, e, el, b, l); }
    e = rle(b, l, -1, &el); emit("rle-auto-guard", e, el, b, l);
    e = rle(b, l, 0x7e, &el); emit("rle-guard-7e", e, el, b, l);
    for (int r = 1; r <= 4; r *= 2) { char nm[40]; sprintf(nm, "xrle-unit%d", r); e = xrle(b, l, -1, r, &el); emit(nm, e, el, b, l); sprintf(nm, "xrle2-unit%d", r); e = xrle2(b, l, r, &el); emit(nm, e, el, b, l); }
    e = follow1(b, l, &el); emit("follow1", e, el, b, l);
    { char *a = rle(b, l, -1, &el); int l3; char *z = zlib_huff(a, el, 0, &l3); emit("zlib-of-rle", z, l3, b, l); }
  }
  return 0;
}
