# Pi target matched-clock validation

Source commit 0d153f815bc574fc4a452ff29c0eb8aa403c08cd; isolated Pi builds with the seven selected feature gates. Same 36 frozen realistic 1+1 clock positions; randomized three-way per root, CPU3, one engine thread, book disabled. The existing Pi v0.22 deployment was unchanged.

| Build | Median depth | Mean depth | Gains/losses vs v0.22 | Nodes/s |
|---|---:|---:|---|---:|
| v0.22 deployed generic | 7.0 | 8.0278 | — | 227729.52 |
| candidate generic | 7.5 | 8.0833 | 3/1 | 228362.92 |
| candidate native | 7.5 | 8.1111 | 4/1 | 238215.19 |

Binary SHA256: incumbent dca229f5f4190763a109ba16c06e13a451192f89c2c2ae961e71aebce00eed2a; generic 674a23e2baf7db1ffb2a0569bdc52e233467e8d5b96c076dca4e56757fef92c3; native 1a7dcef448879e0591965b6ccc015dde2e5880a581a64c3f0771b739047abfd8.

The median depth target is met on deployment hardware. Raw fixtures, records, and summary remain in the isolated Pi validation directory. No release or deployment.
