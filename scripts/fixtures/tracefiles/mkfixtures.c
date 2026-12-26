// Makes the SCF and ZTR test files and what the Staden io_lib decoder (BSD licence, version 1.14.14) reads from them.
// Input: an ABIF trace (Biopython's Tests/Abi/310.ab1, Biopython/BSD licence). It is cut to its first 1500 sample points so the
// fixtures stay small, then written as SCF 3, SCF 2 and ZTR (levels 1, 2, 3) by io_lib. Then each file is read back by io_lib and
// its decoded values are printed as JSON: that is the oracle.
// Build: cc -I<io_lib-1.14.14> -I<io_lib-1.14.14/io_lib> mkfixtures.c <io_lib>/.libs/libstaden-read.a -lz -lm -lcurl -lbz2 -llzma -o mkfixtures
// Run:   mkfixtures 310.ab1 outdir
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <io_lib/Read.h>
#include <io_lib/scf.h>
static void jarr(const char *k, TRACE *t, int n) { printf("\"%s\":[", k); for (int i = 0; i < n; i++) printf("%s%d", i ? "," : "", t[i]); printf("]"); }
static void dump(const char *name, const char *path) {
  Read *r = read_reading((char *)path, TT_ANY);
  if (!r) { fprintf(stderr, "cannot read %s\n", path); exit(1); }
  printf("\"%s\":{\"npoints\":%d,\"bases\":\"%.*s\",\"peaks\":[", name, r->NPoints, r->NBases, r->base);
  for (int i = 0; i < r->NBases; i++) printf("%s%d", i ? "," : "", r->basePos[i]);
  printf("],");
  if (r->prob_A) { printf("\"conf\":["); for (int i = 0; i < r->NBases; i++) { char c = r->base[i] | 32; int q = c == 'a' ? r->prob_A[i] : c == 'c' ? r->prob_C[i] : c == 'g' ? r->prob_G[i] : c == 't' ? r->prob_T[i] : 0; printf("%s%d", i ? "," : "", (unsigned char)q); } printf("],"); }
  jarr("A", r->traceA, r->NPoints); printf(","); jarr("C", r->traceC, r->NPoints); printf(","); jarr("G", r->traceG, r->NPoints); printf(","); jarr("T", r->traceT, r->NPoints);
  printf("}");
  read_deallocate(r);
}
int main(int argc, char **argv) {
  char p[1024]; const char *dir = argv[2];
  Read *r = read_reading(argv[1], TT_ANY);
  if (!r) return 1;
  int np = 1500; if (r->NPoints > np) r->NPoints = np;
  int nb = 0; while (nb < r->NBases && r->basePos[nb] < np) nb++;
  r->NBases = nb; r->base[nb] = 0;
  r->leftCutoff = 0; r->rightCutoff = nb + 1;
  if (1) { // an ABIF file has none that io_lib reads, so give every base some, made up here and only here
    if (!r->prob_A) { r->prob_A = calloc(nb, 1); r->prob_C = calloc(nb, 1); r->prob_G = calloc(nb, 1); r->prob_T = calloc(nb, 1); }
    for (int i = 0; i < nb; i++) { char c = r->base[i] | 32; char *own = c == 'a' ? r->prob_A : c == 'c' ? r->prob_C : c == 'g' ? r->prob_G : r->prob_T;
      r->prob_A[i] = r->prob_C[i] = r->prob_G[i] = r->prob_T[i] = (i * 7) % 9; own[i] = 10 + (i * 13) % 50; }
  }
  set_scf_version(3); sprintf(p, "%s/tiny-v3.scf", dir); write_reading(p, r, TT_SCF);
  set_scf_version(2); sprintf(p, "%s/tiny-v2.scf", dir); write_reading(p, r, TT_SCF);
  sprintf(p, "%s/tiny-1.ztr", dir); write_reading(p, r, TT_ZTR1);
  sprintf(p, "%s/tiny-2.ztr", dir); write_reading(p, r, TT_ZTR2);
  sprintf(p, "%s/tiny-3.ztr", dir); write_reading(p, r, TT_ZTR3);
  printf("{");
  const char *names[] = { "tiny-v3.scf", "tiny-v2.scf", "tiny-1.ztr", "tiny-2.ztr", "tiny-3.ztr" };
  for (int i = 0; i < 5; i++) { sprintf(p, "%s/%s", dir, names[i]); if (i) printf(","); dump(names[i], p); }
  printf("}\n");
  return 0;
}
