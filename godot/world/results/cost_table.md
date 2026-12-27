| world | tier | draw calls (max) | triangles (max, M) | instances (k) | p50 ms | p95 ms | GPU ms | load | budget |
|---|---|---|---|---|---|---|---|---|---|
| balcony_road | full | 1033 | 2.0 | 259 | 9.0 | 21.4 | 8.5 | 20 | over: p95 |
| balcony_road | igpu | 1012 | 2.0 | 226 | 16.5 | 30.6 | 7.2 | 14 | over: p95 |
| flemish_sky | full | 1106 | 1.6 | 458 | 8.8 | 12.6 | 8.5 | 12 | over: p95, instances |
| flemish_sky | igpu | 1066 | 1.4 | 281 | 6.7 | 8.9 | 5.9 | 11 | within |
| hairpins | full | 663 | 1.8 | 267 | 20.9 | 24.6 | 12.1 | 10 | over: p95 |
| hairpins | igpu | 623 | 1.7 | 208 | 10.6 | 16.4 | 9.4 | 16 | over: p95 |
| high_pasture | full | 267 | 1.2 | 238 | 28.3 | 38.5 | 28.4 | 15 | over: p95 |
| high_pasture | igpu | 244 | 1.0 | 143 | 12.2 | 16.6 | 11.7 | 9 | over: p95 |
| holloway | full | 302 | 3.1 | 947 | 12.1 | 14.0 | 7.3 | 15 | over: p95, triangles, instances |
| holloway | igpu | 283 | 2.8 | 771 | 7.7 | 14.7 | 6.5 | 14 | over: p95, instances |
| larch_climb | full | 476 | 2.3 | 284 | 7.7 | 10.5 | 7.1 | 15 | within |
| larch_climb | igpu | 438 | 1.9 | 185 | 21.6 | 24.0 | 5.1 | 13 | over: p95 |
| old_forest | full | 314 | 0.8 | 151 | 5.2 | 16.0 | 4.9 | 11 | over: p95 |
| old_forest | igpu | 277 | 0.7 | 115 | 5.6 | 10.8 | 3.5 | 18 | within |
| poster_country | full | 567 | 1.2 | 142 | 9.6 | 17.9 | 4.8 | 17 | over: p95 |
| poster_country | igpu | 552 | 1.1 | 111 | 4.5 | 18.9 | 4.2 | 12 | over: p95 |
