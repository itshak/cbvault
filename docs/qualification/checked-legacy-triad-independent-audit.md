# Independent checked legacy emission triad audit

Qualification-only branch; **do not merge or publish this Git pin**. Runtime compared exact published CBVault v0.9.1 `08fa0cf8f1d7eaada9ae72ccc33d017c790daeac`, pure published PgnVault-core 0.4.0 repin `3c37d031257bc7ad4fe974197b765137684b336c`, and checked migration `47603f5be8f99d1beeef24a89f7ddad897be68c1` linked to exact upstream `092d14eed1c4b7fa687a89772e4a4c35589c7d7b`. The test-only successor `4b17496fe059c00747510f9c965d8aed1879bdc2` removes a needless borrow; its [focused strict qualification](https://github.com/itshak/cbvault/actions/runs/52486079309) passes. The [original triad](https://github.com/itshak/cbvault/actions/runs/52485368326) has six successful paired jobs; original tests job failed only the now-corrected strict lint.

## Independent raw artifact verification

Each GitHub ZIP SHA-256 was independently checked before reading archived JSON. Forty cells × seven interleaved triads × three arms = **840 individual trials**, all expected record counts,0 failures, exact historical output bytes. Each cross-architecture corpus member manifest (22 members) matched; executable digests were identical across tiers within each architecture. The checked/native binaries and environment records declared exact above identities.

| Artifact | ID | SHA-256 |
|---|---:|---|
| smoke x64 | 18129412963 | 777eba7f71bd26814e9c94b815f07eb3475791f520b2b2da93109b02a6b13794 |
| smoke ARM | 18128854517 | e47cac5326871288718c7bcbe9874050069cb34b12ae7c171cce7bf20e9ee7be |
| rich x64 | 18130760203 | 222fee0f3ad37fc450c051c960437ebfa925f543876df1b2548efb229de291c6 |
| rich ARM | 18128858313 | 7df8483e071b17c8a6433f1eec16686d68de84a0ee737afc3250c47a01e237f4 |
| standard x64 | 18129693652 | 4f2787610e98a5f86b5afad5f4e8cd0e0e5f34ee09d8de22053050db5ccb4a3b |
| standard ARM | 18129658053 | 719140e3086c93caa0aca1ca72820e37ccf844bf1d4a8cf552ec5a18fadc3bb7 |

Expected output SHA-256: 25,000 records, 15,515,493 bytes `6e6eb235825d0d44891765b173333afeb48048a65b83cc3097ef66a168f13995`; 100,000 records, 167,245,397 bytes `60fb20a5261abd6f0700f4c575d261ceddcc11db4f3cb4a87405a39b2a884a0c`; 1,000,000 records, 625,728,560 bytes `b0142bc62c541615fbbc4bfca539155d083f73c7cea1966368da7f65eeca947a`.

Recomputed every paired wall geometric ratio from indexed log ratios, nearest-rank p95 (for n=7, maximum), median CPU/RSS ratios exactly matching original summaries. Independently resampled paired log ratios 20,000 times with reproducible seed 7183; confidence bounds agree with original method.

| Corpus/architecture | Checked vs pure wall range | Worst p95 vs pure | Worst CPU vs pure | Worst RSS vs pure | Checked vs published wall range |
|---|---:|---:|---:|---:|---:|
| 25k x64 | −0.164%..+3.397% | +8.137% | +2.621% | +0.229% | +0.318%..+2.812% |
| 25k ARM | −1.422%..+5.099% | +18.888% | +2.105% | +1.318% | +0.821%..+3.588% |
| 100k x64 | −0.339%..+0.712% | +1.409% | +0.967% | +0.099% | −0.079%..+1.807% |
| 100k ARM | −1.288%..+0.742% | +0.815% | +0.829% | +0.153% | −1.027%..+0.304% |
| 1m x64 | −0.493%..+2.616% | +1.911% | +4.362% | +0.140% | +1.302%..+2.920% |
| 1m ARM | +0.530%..+2.922% | +3.410% | +2.933% | +0.502% | +0.252%..+1.999% |

Independent 1M worst-cell checked-versus-pure 95% intervals: x64 2CBH 4-workers positioned +1.538%..+3.594%; ARM 2CBH 1-worker mmap +2.435%..+3.562%. The small checked safety cost is real; it is not a speedup or zero regression. Smoke ARM classic CBH 4-worker mapped +5.099% paired wall (independent CI +0.568%..+11.087%), p95 +18.888% vs pure and +17.896% vs published, but CPU +0.971%, RSS +0.290%; disclose this isolated tail. Smoke x64 p95 +8.137% versus pure, +2.369% versus published. No favorable-noise rerun or speculative runtime change is warranted.

## Disposition

Accept the exact checked safety design as a measured tradeoff only for eventual owner decision, after upstream policy is actually published and registry-pinned downstream qualification is repeated. Existing valid legacy PGN bytes preserved; deliberately malformed tag handling is separately covered by native tests including atomic worker output. No production Git pin, merge, release or transfer. Pure registry 0.4.0 repin `3c37d031...` remains a separately qualified fallback ([CI](https://github.com/itshak/cbvault/actions/runs/52484216521), [paired native](https://github.com/itshak/cbvault/actions/runs/52484216396)).