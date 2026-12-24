| world | tier | draw calls (max) | triangles (max, M) | instances (k) | p50 ms | p95 ms | GPU ms | load | budget |
|---|---|---|---|---|---|---|---|---|---|
| balcony_road | full | 912 | 2.0 | 259 | 5.4 | 20.8 | 5.1 | 11 | over: p95 |
| balcony_road | igpu | 894 | 1.9 | 226 | 4.3 | 10.2 | 4.1 | 14 | within |
| flemish_sky | full | 1044 | 1.6 | 459 | 7.6 | 8.7 | 7.2 | 13 | over: instances |
| flemish_sky | igpu | 1009 | 1.4 | 282 | 5.7 | 15.8 | 5.0 | 12 | over: p95 |
| hairpins | full | 622 | 1.7 | 267 | 17.5 | 21.1 | 8.8 | 7 | over: p95 |
| hairpins | igpu | 584 | 1.6 | 208 | 6.0 | 8.1 | 5.7 | 8 | within |
| high_pasture | full | 3475 | 1.0 | 406 | 22.2 | 35.7 | 16.9 | 9 | over: p95, calls, instances |
| high_pasture | igpu | 1572 | 0.9 | 253 | 8.9 | 15.9 | 9.9 | 7 | over: p95, calls |
| holloway | full | 537 | 5.0 | 947 | 10.4 | 16.6 | 10.2 | 6 | over: p95, triangles, instances |
| holloway | igpu | 518 | 4.6 | 771 | 5.9 | 8.1 | 5.8 | 11 | over: triangles, instances |
| larch_climb | full | 438 | 2.7 | 284 | 12.7 | 18.4 | 10.6 | 21 | over: p95 |
| larch_climb | igpu | 412 | 2.3 | 185 | 17.7 | 32.9 | 7.1 | 23 | over: p95 |
| poster_country | full | 439 | 1.4 | 140 | 4.3 | 13.5 | 4.0 | 23 | over: p95 |
| poster_country | igpu | 414 | 1.3 | 104 | 2.7 | 23.9 | 2.7 | 17 | over: p95 |
