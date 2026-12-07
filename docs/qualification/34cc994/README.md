# Development package rehearsal

CBVault code at dde82db2ad89a8379c7f3244db618b956071f67f, with the four
MIT license files added in 34cc994d851c5b587e1d96b6a51e2365046ffc04.
GigaChess 0.4.1 development source d7aa8387acf9ed6e838248e6b3607b377ce652af;
ChessDB 0.2.0 development source 06b34e0605ed675696d503db1a7aa21e497fbc6e.

As neither upstream version was published, an isolated git-archive workspace
replaced those development Git dependencies with local versioned paths.
The staging lock was generated once and all six archives assembled using
cargo package --locked --no-verify. Normalized manifests had no path/git
dependencies and all packages included MIT license text. The independent
consumer compiled against extracted archives and a generated lock. Direct
ChessDB and GigaChess types compiled with CBVault's query API. Generated
classic/2CBH fixtures had 256 games each (253 live), and 125 matching
ratings; ordered IDs, first page and exact totals agreed, including CLI
queries in mapped and positioned modes. No licensed files or registry writes.

Archive checksums in the JSON describe these **development staging archives**,
not the maintainer's independently qualified upstream archive, actual registry
packages, or final release VCS/lock. Full registry-only upstream resolution
and byte-identity checks must still pass.
