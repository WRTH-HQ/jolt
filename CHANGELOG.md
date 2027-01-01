# Releases

Each release is the git tag of the same name. The newest is first. The
version numbers are explained in [the roadmap](docs/explanation/architecture-and-roadmap.md#versions).

## v0.8.15

Release v0.8.15 includes 12 features, 2 fixes, 1 performance improvement, 12 refactors: add namespace declarations; add 1-2 GiB streaming and one-shot benchmarks vs OpenSSL; measure latency, CPU, RAM, and footprint vs OpenSSL.

feat:
- **compiler:** add namespace declarations ([`5a6e18d`](https://github.com/WRTH-HQ/jolt/commit/5a6e18d9f5f2baa9f8826ad7873a9e47619e9bbc23ea345928fb835357f29967))
- **bench:** add 1-2 GiB streaming and one-shot benchmarks vs OpenSSL ([`ccd918e`](https://github.com/WRTH-HQ/jolt/commit/ccd918ee9445b9c000dbb00556c3bf3a433d8c716172e47a80d46c7042894acd))
- **bench:** measure latency, CPU, RAM, and footprint vs OpenSSL ([`4a427a9`](https://github.com/WRTH-HQ/jolt/commit/4a427a99ef129547fa829efc0aa31c714e41978d4a13fffcff9499b26a2e84b3))
- **cli:** add docs link footer to main help ([`a270399`](https://github.com/WRTH-HQ/jolt/commit/a270399f1e009045b5f654fd4311f10f5afb361ecdcc14a3ca62cb7375b4cdb0))
- **cli:** redesign help, flags, tips, and project defaults ([`e77849b`](https://github.com/WRTH-HQ/jolt/commit/e77849bccd617c1a9cf1c1a71758a23651df1bd0660b07edc083688f73c449c6))
- **crypto:** mark Ed25519, X25519, and secureEqual @mustUse ([`12e151a`](https://github.com/WRTH-HQ/jolt/commit/12e151a41eee6bf09a322279c64e24a61a8bfddda2cbd929fa0419a26285a5f1))
- **tls:** add P-521/X448/Ed448, SNI, TLS 1.2 tickets, 0-RTT, QUIC ([`494a2b5`](https://github.com/WRTH-HQ/jolt/commit/494a2b521bedcdf0d6e0add5f679bd0ceda721dd6cb60efbba68dd9302a37cdf))
- **x509:** add PKI checks, PBES2, cert gen, macOS roots ([`1517e9d`](https://github.com/WRTH-HQ/jolt/commit/1517e9d74e6527916aac0b073632eb4181ce0f7d30b9c94dc993a6c64703e124))
- **crypto:** add P-521, secp256k1, X448, and Ed448 ([`312f0b9`](https://github.com/WRTH-HQ/jolt/commit/312f0b99b922d48683c47af0ef691da63a2ec904989dd4a13170c057b27d0f61))
- **crypto:** add XChaCha20-Poly1305, AES-CTR/CBC, RSA-OAEP, and RSA keygen ([`670d379`](https://github.com/WRTH-HQ/jolt/commit/670d37964e7f88579051c97ceb03d5eefcba5c80c0a272e10cc119cf7f226990))
- **crypto:** add streaming hashers, HMAC, BLAKE2b/3, Argon2id, and Scrypt ([`534a92e`](https://github.com/WRTH-HQ/jolt/commit/534a92eb91dc599846bf3420c78a8ab781838d3f9b1e31a271cb4aa26dff10de))
- **compiler:** allow multiline templates in asm(...) ([`92fcbe2`](https://github.com/WRTH-HQ/jolt/commit/92fcbe268158f466abd7fc85f92e34671b4a84060ed5cfb4b9b035fa3eb04c2b))

fix:
- **install:** silence PowerShell progress bar on Windows ([`922d415`](https://github.com/WRTH-HQ/jolt/commit/922d4159f8b34a9e47771d8c68e8afa277f249857fd36aedc41316a71b45d0a0))
- **windows:** enable UTF-8 console and fix jolt upgrade SHA256SUMS ([`6a828f6`](https://github.com/WRTH-HQ/jolt/commit/6a828f6f8bfe5ba04295ac59268341a48be0eb95c20718a065c3078c9b095c02))

perf:
- **crypto:** stitch AVX2 ChaCha20 with scalar BMI2 Poly1305 ([`e7b07be`](https://github.com/WRTH-HQ/jolt/commit/e7b07bee6497fa6657b733efb8fde14b1ff9a21980b575e37db045ead07b0777))

refactor:
- **std/time:** group calendar, timezone, and abort APIs under Time and Abort namespaces ([`3af6e41`](https://github.com/WRTH-HQ/jolt/commit/3af6e41cf5fdbe9c891a897d59f8f581b77bfa114e7c689bc8f339c163b30532))
- **std:** convert remaining utility classes to namespaces and drop dead code ([`98cebca`](https://github.com/WRTH-HQ/jolt/commit/98cebca9d6648f0adfd67adac6d29c46d72ca3a53fa032c37d4c7d7e686a2531))
- **std/math:** convert Float and Int to namespaces without wrappers ([`7d7b92b`](https://github.com/WRTH-HQ/jolt/commit/7d7b92b6062cf3f613051c8e5680b06e43cbcaa98da59960e23536a34dc1249e))
- **std:** remove dead helpers, unused imports, and Rsa.generate wrapper ([`f54b718`](https://github.com/WRTH-HQ/jolt/commit/f54b71803d309e2ea7f0f8a949b31b8a28e769cb0c8b5141b8b4e8f349f4d8be))
- **std:** convert std/log, std/os, and std/cli to namespaces ([`1387632`](https://github.com/WRTH-HQ/jolt/commit/13876329457dfdda375485457f9bea6ed41a3867f1ba9cc91c795bf77dd6ddcd))
- **std/http:** group Http, Ws, Cookie, and Multipart under namespaces ([`f1cfc62`](https://github.com/WRTH-HQ/jolt/commit/f1cfc6272da6e12ba3b7f4a0c955841797c2abc7d5b7f3c8c70a8c71df42ccfc))
- **std/crypto:** group algorithms and types under namespaces ([`fceb200`](https://github.com/WRTH-HQ/jolt/commit/fceb2000bf672894a58c9535f6ebbc08cc92b26fa303d12a5794e274fbb29016))
- **std/net:** group Tcp, Udp, Unix, and Dns under protocol namespaces ([`9d2fd03`](https://github.com/WRTH-HQ/jolt/commit/9d2fd03bc61213629d72aae9a9be56cba0c775bacb2904aa0f762dc0e702c55e))
- **std:** group std/net and std/crypto/tls APIs under Tls namespaces ([`2e891ec`](https://github.com/WRTH-HQ/jolt/commit/2e891ec4dd5dd882ad07a4e4570b3bbbaf23492bc63632bf02bf2cfc72b75ae6))
- **net:** remove deprecated TlsStream and TlsListener wrappers ([`456e198`](https://github.com/WRTH-HQ/jolt/commit/456e198d03d18503fcde604e115a64f53b994e641f9686494349c651623d849d))
- **crypto:** deduplicate software AES-GCM and prune dead helpers ([`7a7ebad`](https://github.com/WRTH-HQ/jolt/commit/7a7ebad0bac4e20337b51ec202f2fe7df3f3213578d88fad11c18ec5dc31b0c0))
- **crypto:** deduplicate hot paths and flatten wrappers ([`c3b7c14`](https://github.com/WRTH-HQ/jolt/commit/c3b7c14d20dabe84b44388fa53111d34de2c38b61bbed6bc7355174fd2cd17da))

test:
- **net:** switch net-udp-and-tls to Tls.connect ([`a649ca2`](https://github.com/WRTH-HQ/jolt/commit/a649ca20ccc3845a5ab1796a8badf0259879b4193a50599882c5b57c4ee5510b))

docs:
- **time:** complete ZoneOffset, TimeZone, and ZonedDateTime reference ([`d751cb3`](https://github.com/WRTH-HQ/jolt/commit/d751cb358baba9d73a00c92ff44c8dcc011f364388a666a4edde1908924ef523))
- **math:** clarify global Math prelude vs std/math namespaces ([`72a8630`](https://github.com/WRTH-HQ/jolt/commit/72a8630c3f2323d080519ad886d63563971412f2d54100c8c52a76c63858ba52))
- sync std/net, std/crypto index, and bench/tls README ([`b760ef8`](https://github.com/WRTH-HQ/jolt/commit/b760ef8d5c9072bf023ada6cb213c2692ed80a70a681303b4ff44697c8a55947))
- **std:** add unaudited crypto and TLS security notice ([`672be2f`](https://github.com/WRTH-HQ/jolt/commit/672be2ff0d83bcf5baebd20cca15d2d1faa05226541e4c38f7f8a79816865b6f))
- **std:** document pure-Jolt crypto, X.509, TLS, and QUIC APIs ([`985c7ce`](https://github.com/WRTH-HQ/jolt/commit/985c7ce491a595a3dc80002c50e93dc9f23ce50a412fbb2ad3aa92816a97844f))

chore:
- drop dead TLS exchange helpers, dedupe exportItem, highlight namespace ([`090392a`](https://github.com/WRTH-HQ/jolt/commit/090392a3e426a076ed7aa065bffa0d0fa9a304602fd8201efa6a98d3f4d91ec9))

other:
- **crypto:** format inline asm blocks as multiline templates ([`7836ddb`](https://github.com/WRTH-HQ/jolt/commit/7836ddb04dbf9717c71d0c11cad894c9eb5672c0bc35645e7a2036ac11600101))

**Full Changelog**: [`v0.8.13...v0.8.15`](https://github.com/WRTH-HQ/jolt/compare/v0.8.13...v0.8.15)

## v0.8.13

Release v0.8.13 includes 11 features, 2 fixes, 14 performance improvements, 2 refactors: add @simd layout and AVX2/ARM64 SHA intrinsics; add AEAD-only TLS 1.2, TLS 1.3 PSK resumption, and fix ML-KEM modQ; add pure-Jolt TLS 1.3 with X25519MLKEM768 PQC and replace libssl.

feat:
- **compiler:** add @simd layout and AVX2/ARM64 SHA intrinsics ([`207a321`](https://github.com/WRTH-HQ/jolt/commit/207a321c9ff78fa14056020cd40af4be9f3eaef6f7b0a421aa750417b83027dc))
- **tls:** add AEAD-only TLS 1.2, TLS 1.3 PSK resumption, and fix ML-KEM modQ ([`96072dd`](https://github.com/WRTH-HQ/jolt/commit/96072ddc7912eac233858b7779526f605ba65d91fd199114e38125b07723a3a7))
- **tls:** add pure-Jolt TLS 1.3 with X25519MLKEM768 PQC and replace libssl ([`6ada0d6`](https://github.com/WRTH-HQ/jolt/commit/6ada0d629448b1ec53bc3cfa2737bad9b105257b5677c04d1f8b75f138522c77))
- **crypto:** add ASN.1 DER, PEM, X.509 v3 verifier, and OS root CAs ([`eaf0313`](https://github.com/WRTH-HQ/jolt/commit/eaf0313f10ae4fcff1196d09d76cc2dc0bc9ae629a1a79deb6425f8dd8f8e202))
- **crypto:** add NIST P-256, P-384, and RSA PSS/PKCS#1 v1.5 ([`14d5b59`](https://github.com/WRTH-HQ/jolt/commit/14d5b5952b9d2bae5e4ee85c8723441ea197f6fca935ea7a07ccf5cd033fdf7a))
- **crypto:** add FIPS 202 SHA-3/SHAKE and FIPS 203 ML-KEM-768 PQC ([`79b46b2`](https://github.com/WRTH-HQ/jolt/commit/79b46b2a584893ed4dd61402f56afac6cdc5e9d90c323c9bc491b6b900d2c870))
- **crypto:** add AES-128-GCM, ChaCha20-Poly1305, SHA-384, and HKDF-SHA384 ([`1307f69`](https://github.com/WRTH-HQ/jolt/commit/1307f69ca9867f8c3117103fb45617b2a0da65e416799461d6660538a9a4b033))
- **crypto:** add pure-Jolt hardware AES-GCM, 5x51 Curve25519, and SHA-2 ([`d40b160`](https://github.com/WRTH-HQ/jolt/commit/d40b1604144fd8f49b6c8180764d9a8fc2319aedfe224e40498180388df4c271))
- **compiler:** add @targetFeature and crypto/SIMD intrinsics ([`c929971`](https://github.com/WRTH-HQ/jolt/commit/c929971f4907086075a367e97cf6c6fda091c74eb7f84ccf4a1b3ced410f1906))
- **crypto:** add Windows BCrypt AES-GCM and pure-Jolt AEAD/Curve25519 fallbacks ([`63c0983`](https://github.com/WRTH-HQ/jolt/commit/63c0983eeaed8a312b6cd347db3b556fffca1fb534c6807d035a347ecd00dae0))
- **cli:** add grouped colored help, per-command docs, and typo hints ([`a6be204`](https://github.com/WRTH-HQ/jolt/commit/a6be20413f293b52a7f8b485bc094742a6167c0bdcd6ab35d938e27d3e18313a))

fix:
- **codegen:** preserve 1-CGU cache hits while inlining stdlib ([`03abeec`](https://github.com/WRTH-HQ/jolt/commit/03abeec82ec0bd9766de7935260ae23d40a0cb905a90be925e91c3ece2a5b83f))
- **cli:** inherit stdio in Windows jolt run and forward Ctrl+C to child ([`a332d70`](https://github.com/WRTH-HQ/jolt/commit/a332d7020100eab4eafff11ab223656ae02d273536d22ecfb070b04893089ef9))

perf:
- **crypto:** tile AVX2 ChaCha20-Poly1305 in 4 KiB L1-hot chunks ([`111b138`](https://github.com/WRTH-HQ/jolt/commit/111b13879c1ff56c5aea85a67db195390ae06566db7eb5be144682accc92627d))
- **crypto:** add pipelined 2-block AVX2+BMI2 SHA-512 asm kernel ([`c1befbd`](https://github.com/WRTH-HQ/jolt/commit/c1befbd2636f646f80b6fd209973b865c73c46714af2b62d0230b5c621951f47))
- **crypto:** add pipelined 8-block and 2-block AVX2+BMI2 SHA-256 asm kernels ([`6436783`](https://github.com/WRTH-HQ/jolt/commit/643678379f0eb889666c63db4dc7fd9e6c2277245110d0922eb0253af2bfb18f))
- **crypto:** add AVX2 radix-2^29 RSA-1024 and BMI2 32-limb kernels ([`7fbf45e`](https://github.com/WRTH-HQ/jolt/commit/7fbf45eaac4039ed2fa3f6fdf8fe3a6563ab1f61010888bafcb4a0bbd8969f70))
- **crypto:** add 8-block AVX2 ChaCha20 and 4-way AVX2 Poly1305 asm kernels ([`eb0723e`](https://github.com/WRTH-HQ/jolt/commit/eb0723e483522786f79cfb9bcd2b653b0da1237b85ac7a4513aaeaa698eef638))
- **crypto:** add x86_64 BMI2/AVX2 kernels to X25519 and Ed25519 ([`dbf8a13`](https://github.com/WRTH-HQ/jolt/commit/dbf8a1356593023297b048b6d2e17da8f3a30e5d203ce2527f0c421afc56e4d0))
- **crypto:** add x86_64 BMI2/AVX2 inline asm kernels to P-256 ([`ac1ee23`](https://github.com/WRTH-HQ/jolt/commit/ac1ee232f5f9071052c32fd0634a73e42d1e1fe49cbdb86e8a92e5fdc9698aa5))
- **crypto:** add x86_64 BMI2 mulx and AVX2 gather kernels to BigInt ([`8c72bcf`](https://github.com/WRTH-HQ/jolt/commit/8c72bcff22846809d4f6d557e96789af3fd491b815f467d6d22b934456886019))
- **crypto:** add dedicated 4-limb P-256 engine with 6-bit comb and affine wNAF ([`2244f02`](https://github.com/WRTH-HQ/jolt/commit/2244f02f2bbe349d683c072aa41cc3d51456bb001fa0e1506bc1d4b57be80fe1))
- **crypto:** optimize BigInt Montgomery math and add RSA CRT signing ([`397b5b8`](https://github.com/WRTH-HQ/jolt/commit/397b5b80dd8aaebf31cbb45a0014af24c8b3dd470355e87d90940549b2114d2e))
- **crypto:** vectorize ChaCha20 (6-block AVX2 / 4-block NEON) and 2-way Poly1305 ([`8aedf4d`](https://github.com/WRTH-HQ/jolt/commit/8aedf4d241751b1f4f5772cf242c1cd5dd27597b2918f9ba253d844f00d4ff70))
- **codegen:** keep foreign AvailableExternally bodies for release cross-CGU inlining ([`2238eb3`](https://github.com/WRTH-HQ/jolt/commit/2238eb354c1af7b9522f48971752f05f90dd565b985e63d36b0560ede1031f24))
- **tls:** cache pre-expanded AES-GCM keys and zero-copy TLS 1.3 records ([`f3b3599`](https://github.com/WRTH-HQ/jolt/commit/f3b3599f222aef85e895aec51e4a15bdd906e103ee262526df539095cd24d543))
- **crypto:** interleave dual-lane AVX2 SHA-256/512 and add ARM64 SHA-512 ([`e6e4bb0`](https://github.com/WRTH-HQ/jolt/commit/e6e4bb09d73699615fd8079005760b80df48353bdc7f5036700e75bed820193f))

refactor:
- **crypto:** remove libcrypto, libssl, and BCrypt AES-GCM wrappers ([`46541fd`](https://github.com/WRTH-HQ/jolt/commit/46541fd721401274ddfa0b83cb22f9d6983ea22aa5a2ea49a785dc1c3d413581))
- **crypto,tls:** simplify X509, Pem, Rsa, and Tls public APIs ([`0c11361`](https://github.com/WRTH-HQ/jolt/commit/0c1136159b4577c37a56dd5e2fd93c356c4119ce6b7e504a68ffff82afc32eb4))

chore:
- **bench:** add paired Jolt vs OpenSSL TLS benchmark suite ([`c55077b`](https://github.com/WRTH-HQ/jolt/commit/c55077ba97c577ca3bd9fd16ae396c8372e8bceb2354b24f016c2569703acc79))

**Full Changelog**: [`v0.8.12...v0.8.13`](https://github.com/WRTH-HQ/jolt/compare/v0.8.12...v0.8.13)

## v0.8.12

Release v0.8.12 includes 1 feature, 1 fix, 9 performance improvements, 1 refactor, 1 CI update: make Standard Library sidebar section collapsible.

feat:
- **website:** make Standard Library sidebar section collapsible ([`b3c2e12`](https://github.com/WRTH-HQ/jolt/commit/b3c2e12001403d28ec4a5aec0d936756bf9138460de1922e16e5e63dd5352c6d))

fix:
- **website:** link Docs menu to /docs/ hub ([`9406146`](https://github.com/WRTH-HQ/jolt/commit/940614651a86ce5eb9b305403983bd6e47c6317289dd6fd8299d6702082d0a64))

perf:
- **core:** carve slab chunks from superblocks and cap slab sizes ([`9768c59`](https://github.com/WRTH-HQ/jolt/commit/9768c59c63ad71a92bf2a875b15b831fbd28d795310b39bc109638d1736ec1ad))
- **codegen:** inline direct-await completion and coro.destroy ([`d595189`](https://github.com/WRTH-HQ/jolt/commit/d59518940430f508e80b36e8a81a1b4f47447c29884fde007ee5d1e647d988e1))
- **core:** add symmetric transfer and lock-free task release ([`67c42ca`](https://github.com/WRTH-HQ/jolt/commit/67c42ca925899168f57fb15ed52551b19f85855465026300b7d5922e49da776e))
- use 1-bit multi-threaded flag for refcounting ([`7ccd6b5`](https://github.com/WRTH-HQ/jolt/commit/7ccd6b5fd8c35214fefd9de86d26cd6ad18c4c9a0e56d3d19756b0fa125a8d78))
- **core:** use release stores and pause backoff in runtime ([`0c21000`](https://github.com/WRTH-HQ/jolt/commit/0c210003362d79dbfd39d0d7ea3f19661de961149e5765bbe493ca4853d78423))
- **core:** expand TLS slab allocator to strings and tasks ([`073fbf6`](https://github.com/WRTH-HQ/jolt/commit/073fbf65e8cae3ea98df42daaae091a5d363a9c973d9b543bcf5bf5c19d56952))
- **codegen:** version strided loops and tag MultiArray TBAA ([`0eb7260`](https://github.com/WRTH-HQ/jolt/commit/0eb726049e1515c7cf13a721b30708aa2584e53821806173b44a353248c54a7d))
- **codegen:** elide outer tags on discriminated unions ([`8aea8fb`](https://github.com/WRTH-HQ/jolt/commit/8aea8fb57cad791a24e0d7cccf15702068e8595f062d2466242bea7238fabbcd))
- **codegen:** reorder struct fields by alignment ([`31c1948`](https://github.com/WRTH-HQ/jolt/commit/31c194875d4f207cbf8fa584e4f4efaa2af712c48803a214ef7d050bbc3dc414))

refactor:
- re-enable @linear on compiler and core guards ([`185624e`](https://github.com/WRTH-HQ/jolt/commit/185624e7b3817ce8f4818a665593909aa0b71e29b839ee2ffadec11d9a9366ff))

docs:
- deduplicate std/mem, @mustUse/@linear, and TS difference tables ([`7419c31`](https://github.com/WRTH-HQ/jolt/commit/7419c3167fb2c697f387875e0f3416df05b5b6a1397c98a9a1dcfda66c7e42c4))
- cover numeric and sized integer enums in tutorial and reference ([`376c33b`](https://github.com/WRTH-HQ/jolt/commit/376c33b308682cc66bfa36d50978d75de1d90e01a204715dcde168ad35cf3762))
- switch index, website, and tests to Diataxis layout ([`a261057`](https://github.com/WRTH-HQ/jolt/commit/a261057cde3f64510993cec8a95b4ddf25daf402461dba32de54654afc86fd19))
- add explanation quadrant ([`e26aa41`](https://github.com/WRTH-HQ/jolt/commit/e26aa41d01f3274664e3c809a7dc83f79fd0388be0d31c001f81bd1bb3b19f1b))
- add language, CLI, and stdlib reference quadrant ([`339523e`](https://github.com/WRTH-HQ/jolt/commit/339523e33cfd1fb26d942f4dd181459c3a25acfdad4c2dd2acf8240401ae6269))
- add how-to guides quadrant ([`db33b3f`](https://github.com/WRTH-HQ/jolt/commit/db33b3f7fbb919baee282be9c999fa6c538b0851fb4b40dc71ea752f58173148))
- add tutorials quadrant for beginners ([`b92bbd3`](https://github.com/WRTH-HQ/jolt/commit/b92bbd3ea86cc61b69f7f1cbfda1cce228290011eeb2d8ae9c7a1319b27dbf41))
- clarify optional values heading in getting started ([`4d61859`](https://github.com/WRTH-HQ/jolt/commit/4d6185990a8c34ef7146ab7c9e5703b35c89126303718b86f6c08e47f731d7cf))

ci:
- skip duplicate merge runs, ignore non-code paths, and cache release deps ([`85af72a`](https://github.com/WRTH-HQ/jolt/commit/85af72aa6ddce38030fd69ef75b6f95051f2074f78f0ec4ac88c2db9011f8d1a))

chore:
- **agents:** add documentation-writer skill ([`82d549e`](https://github.com/WRTH-HQ/jolt/commit/82d549ee1bb6dc90f5c3ddcfb77cf23759b6e5fb0f3892746e6685e60922d732))

**Full Changelog**: [`v0.8.11...v0.8.12`](https://github.com/WRTH-HQ/jolt/compare/v0.8.11...v0.8.12)

## v0.8.11

Release v0.8.11 includes 5 features, 1 fix, 3 performance improvements, 2 refactors: allow repeated _ discard bindings; annotate error, builder, and pure APIs with @mustUse; support @mustUse on class and interface methods.

feat:
- **sema:** allow repeated _ discard bindings ([`5be5c06`](https://github.com/WRTH-HQ/jolt/commit/5be5c067ea6b851af6becbfcc931400db8ddda2ab73a0b8dca987ebf30a8bd5f))
- **std:** annotate error, builder, and pure APIs with @mustUse ([`89835fe`](https://github.com/WRTH-HQ/jolt/commit/89835fe0e6cd2476a03875468fc046f2fdda49c404849aa010df8fa42e68f293))
- **sema:** support @mustUse on class and interface methods ([`4acdb8e`](https://github.com/WRTH-HQ/jolt/commit/4acdb8ede185348e06e863fe122a4c1e731a92ef239b21d6c7d428d4d75c35d0))
- **sema:** add path-sensitive CFG null-borrow precision ([`3807832`](https://github.com/WRTH-HQ/jolt/commit/380783237defe342d6c0c6f9e86c402e28db3e34735effcff414993761c4c049))
- **sema:** add @mustUse and @linear attributes ([`582efa3`](https://github.com/WRTH-HQ/jolt/commit/582efa3fbd8c607864a3e9737ccd4600a6d84866fac38e1462daa70afc83ef36))

fix:
- **sema:** track interface method calls in ownership flow ([`7906875`](https://github.com/WRTH-HQ/jolt/commit/7906875b9af14c3be70c67d00c0917e4ca700a497c92b323e5e77a69d7fea7de))

perf:
- **runtime:** add completion-based io_uring buffer pool ([`fb96683`](https://github.com/WRTH-HQ/jolt/commit/fb9668392ddf73fde753cd67d80e72eeb9612673cf9681e59ef63c626cfce7c0))
- **codegen:** add Perceus in-place box reuse ([`e0b575e`](https://github.com/WRTH-HQ/jolt/commit/e0b575efd962c89d290ee3b867e5c2736a4b93c553f23bd01cbfbcce232cb937))
- **codegen:** add escape analysis stack promotion ([`5063757`](https://github.com/WRTH-HQ/jolt/commit/50637576defa3f1edfacea74e27bf385f9002646f0f598e6f78cc763c43d27cc))

refactor:
- **runtime:** enforce @linear lock guards in core ([`10f6554`](https://github.com/WRTH-HQ/jolt/commit/10f65549fd3315205f70b62e255c05bfe84760c60cb8eeca7a6025087e715e81))
- **compiler:** enforce @linear tokens for checkpoints and scopes ([`a673a1c`](https://github.com/WRTH-HQ/jolt/commit/a673a1c7bbdfa9e62b85bf5b82c4f03a29b0f72c9d64ee06becb96c4e07c7cad))

docs:
- document _ discard bindings and @mustUse usage ([`0500a27`](https://github.com/WRTH-HQ/jolt/commit/0500a27b7ea980f2cc537fd83c993124ce85755a5a996eb48eaa1ac60b48e449))
- remove em dashes and tighten prose ([`09565ee`](https://github.com/WRTH-HQ/jolt/commit/09565ee5a4572bd964707d9759e80d79db5b6a7e6f294d6e09413a15f71c3be9))
- document @mustUse, @linear, and runtime optimizations ([`45cd0e5`](https://github.com/WRTH-HQ/jolt/commit/45cd0e59975f2433d458ec42f0217f089faa4d24fdc714f9a10ef8866ce09fd1))

chore:
- **bootstrap:** defer @linear annotations until v0.8.11 seed ([`27a382d`](https://github.com/WRTH-HQ/jolt/commit/27a382dfd22f2e081acdc64d4f8a7549c3adf5ea728fadf7f3388087976dfe60))

**Full Changelog**: [`v0.8.10...v0.8.11`](https://github.com/WRTH-HQ/jolt/compare/v0.8.10...v0.8.11)

## v0.8.10

Release v0.8.10 includes 9 features, 1 fix, 8 performance improvements, 6 refactors: add soa_sim and arena_burst workloads; emit SoA LLVM IR for MultiArray<T>; add MultiArray<T> builtin type and checking.

feat:
- **bench:** add soa_sim and arena_burst workloads ([`a6b5019`](https://github.com/WRTH-HQ/jolt/commit/a6b5019767cf945ebad2e54111479d8dffdbdae07520daa3d7d9ebe9b551a00d))
- **codegen:** emit SoA LLVM IR for MultiArray<T> ([`d3db4c6`](https://github.com/WRTH-HQ/jolt/commit/d3db4c68da6fa2336fcb9e61d4f1e95aa41ec34927674374e9378cfb207ddbfe))
- **sema:** add MultiArray<T> builtin type and checking ([`908a0e5`](https://github.com/WRTH-HQ/jolt/commit/908a0e5eff342227edec55bf4e62ff96636d443d6791aed24482525a7124d159))
- **math:** add safe.div, safe.rem, and clamp.mul ([`99e36e3`](https://github.com/WRTH-HQ/jolt/commit/99e36e317ee7491b0c1c703cf77d4a793c7daddcf41de603a3affef162db220a))
- **sema:** refine field-path and index borrows ([`cf23bdd`](https://github.com/WRTH-HQ/jolt/commit/cf23bdd2b7d98850a60ce1c603ffe9ed823a2c0c7171e6162ac5427d23f96775))
- **std:** add consuming close on resource handles ([`dc86a90`](https://github.com/WRTH-HQ/jolt/commit/dc86a9037e6a6ad0f061716dc13d28908dcd874b90c5ac212de684ce6ffa2ea0))
- **collections:** add MultiArray2, MultiArray3, and MultiArray4 SoA containers ([`76c2e9c`](https://github.com/WRTH-HQ/jolt/commit/76c2e9c9932eb2be7771c7cb49ca9b7a17b06d01fa970e9b20418f025d8f5b54))
- **mem:** add safe scoped Arena.slice views ([`88a23a4`](https://github.com/WRTH-HQ/jolt/commit/88a23a45f3028972f5d2924df943ba39981f6a0626a1b6f000c21735c0284b4d))
- **test:** add deterministic seeded async scheduler and Test.explore ([`c6c9df7`](https://github.com/WRTH-HQ/jolt/commit/c6c9df70f83181198dda8b64b0ad332638e925351e118708a624f2d48d0c658e))

fix:
- **sema:** mark MultiArray mutations as whole-container ([`50997bd`](https://github.com/WRTH-HQ/jolt/commit/50997bdd80cfedecd92fadc38c6af33ec51e60611a4e4dbed9d3b3c2ba67fb22))

perf:
- **syntax:** skip @target-excluded stdlib imports in sysroot ([`6263ffa`](https://github.com/WRTH-HQ/jolt/commit/6263ffaeeed42667fe1bc25e08238d7dd1912d316b2ec02ebac22467db240f6d))
- **bench:** align arena_burst.jt with C, Rust, and Go ([`3e2d44c`](https://github.com/WRTH-HQ/jolt/commit/3e2d44c4e4bd917d04da67724689719a7fc176626f87925a2eb7efbf16b4f13d))
- **codegen:** optimize Arena.slice, MultiArray, and View BCE ([`98fa863`](https://github.com/WRTH-HQ/jolt/commit/98fa8632da53c67c2dfd4a5d3520fe9afd41a3fc013b3da99ecc5dc813bb1561))
- **runtime:** add Linux io_uring poller and per-worker rings ([`a01f970`](https://github.com/WRTH-HQ/jolt/commit/a01f970d7d2a37ba3eeccdde1eb44c04cb167f0099b8dff2e695629fa1dcc01d))
- **codegen:** emit noalias on readonly borrows and dereferenceable on receivers ([`2c42e89`](https://github.com/WRTH-HQ/jolt/commit/2c42e89e3b3b4e41ef97fd493d111fca223892b932432a6aeab4d32e3e17e549))
- **string:** reuse unique heap buffers in case and replace ([`d2038e4`](https://github.com/WRTH-HQ/jolt/commit/d2038e434c408e6e4d49c70630898a7b7574434dbfc687f03016066384b39079))
- **runtime:** batch cross-thread slab frees per thread ([`b6873f5`](https://github.com/WRTH-HQ/jolt/commit/b6873f5be3b72971951ba50d50cd8d0807b257e77e3310939a1e26eae4459bc0))
- **runtime:** skip atomics in single-threaded box and closure RC ([`2c55a3c`](https://github.com/WRTH-HQ/jolt/commit/2c55a3c5f78f576c488d07c91192ba6cad0698ed36ff57afa829f01fd0e26870))

refactor:
- **std:** use @target for OS-specific platform code ([`50cb4e6`](https://github.com/WRTH-HQ/jolt/commit/50cb4e650c7af78239a88b6d87638f341d4f3b4c3a40cd1184c5d88f606be9e2))
- **core:** use @target for OS-specific sys backends ([`d30fb15`](https://github.com/WRTH-HQ/jolt/commit/d30fb15443c2697111639656afd85f58344b9b4d950014d5f14da5239715fb8c))
- **std:** remove deprecated flat aliases ([`e070a19`](https://github.com/WRTH-HQ/jolt/commit/e070a19479385aebb423ebfee374c6dd574857c124d989874b9e5185ee6d6262))
- **sema:** remove legacy flat stdlib hooks ([`f45a2df`](https://github.com/WRTH-HQ/jolt/commit/f45a2dfa22b1a5d1d5fff84f55785b6769e27e5f021d46d0a95f1f0c96f20bea))
- **compiler:** migrate stdlib callers to Noun.verb ([`2290107`](https://github.com/WRTH-HQ/jolt/commit/2290107df383e55b1869723c6d804bd2dca1dc45cf11d331b609a0531aaeeaa6))
- **std:** remove MultiArray2, MultiArray3, and MultiArray4 ([`96aafa6`](https://github.com/WRTH-HQ/jolt/commit/96aafa610fa52ddcfee21da228a1978ece23ff662a4af27b8fe60e350c9537a1))

test:
- migrate tests and scripts to Noun.verb stdlib ([`aedbbf8`](https://github.com/WRTH-HQ/jolt/commit/aedbbf8c7e0d308f754dd74700ce6e7db9f91eebcde995dcd5668a5df56aa820))
- **collections:** update multi-array test for MultiArray<T> ([`d05e425`](https://github.com/WRTH-HQ/jolt/commit/d05e4252abc1b72ffe3450cff5560243c169488bdfb2c75ae31016914882b6d2))
- **collections:** add MultiArray<T> error and borrow tests ([`68550f5`](https://github.com/WRTH-HQ/jolt/commit/68550f5291aadc6bf4214c3fda5eb084fd26a66c23138838820e1e93e370957a))
- **math:** update unknown-member check for clamp ([`0b10d3e`](https://github.com/WRTH-HQ/jolt/commit/0b10d3e5d351be692d4ac7945107f87da2d893c134a921bd366a613ecaeb64f5))
- **runner:** update expected suite file count to five ([`9f1ce79`](https://github.com/WRTH-HQ/jolt/commit/9f1ce79824c18fbc433214f75356562ab0464cbfd297f21a43c197821dc40c03))

docs:
- **website:** refresh 23-workload benchmarks after codegen opts ([`ee0a088`](https://github.com/WRTH-HQ/jolt/commit/ee0a088ed9fbe1fd2501facbe9ec4505b5cefbfb8b59e68219c945d2c6756563))
- **website:** refresh 23-workload benchmark results ([`da7b4cb`](https://github.com/WRTH-HQ/jolt/commit/da7b4cbeb6dcbda950d1f89a3294712ee8c464b323fe52d5184d71f5b86cfb63))
- **collections:** document MultiArray<T> ([`f7fedc8`](https://github.com/WRTH-HQ/jolt/commit/f7fedc8f1552339c4fb3f29c31a30ee89934dd66b576bc58ec0614da1ee8a7fe))
- document new std APIs and borrow precision ([`17a0c8f`](https://github.com/WRTH-HQ/jolt/commit/17a0c8f0d4e43aaddac1117d91a6e6fc3069387ca7009fdeb9e16933710c0b70))
- **spec:** rewrite decisions and roadmap with pre-1.0.0 stability notice ([`ffbb35f`](https://github.com/WRTH-HQ/jolt/commit/ffbb35f5b7d8e2722f29512ade29873b8f499282e6e331cd2f00865b91a0e5f5))

chore:
- **examples:** update APIs and add MultiArray example ([`f6f6077`](https://github.com/WRTH-HQ/jolt/commit/f6f60772494d46bf84ba2448def2a4bda72b8cb200f0ecf9ce4145f64da99194))

**Full Changelog**: [`v0.8.9...v0.8.10`](https://github.com/WRTH-HQ/jolt/compare/v0.8.9...v0.8.10)

## v0.8.9

Release v0.8.9 includes 20 features, 10 fixes, 7 performance improvements, 3 refactors: add musl targets, --static, cross-linker detection, and jolt audit; add Clippy-style lints and std/iter lazy iterators; add jolt test --doc doc-test runner.

feat:
- **codegen,cli:** add musl targets, --static, cross-linker detection, and jolt audit ([`0a1aeff`](https://github.com/WRTH-HQ/jolt/commit/0a1aeff24f9bff14e04be3934f49d7059ee2934b50d7cda1fc80d89eb1108280))
- **sema,std:** add Clippy-style lints and std/iter lazy iterators ([`8a8a6c0`](https://github.com/WRTH-HQ/jolt/commit/8a8a6c09ac955b5d4b8f1ef9594722092a8d6aa707bce8100ea134445d90a03c))
- **doc,cli:** add jolt test --doc doc-test runner ([`91bdebb`](https://github.com/WRTH-HQ/jolt/commit/91bdebb9802dc0e9c1d253ac595cb03ac43f4c29ce606a26b1204a06ce1af7b8))
- **lsp,cache:** add live module overlays, stdlib cache, and signature diffing ([`8ecd253`](https://github.com/WRTH-HQ/jolt/commit/8ecd2534c08eec1f9c8489f0fa9c99961759df97f8bcbef5dfdd86e93b735c50))
- **codegen,cli:** add --sanitize flags and compiler fuzzer ([`eff1189`](https://github.com/WRTH-HQ/jolt/commit/eff1189e2f5c7436ac098feed33a9cfe08af75b0eb28f5ea71d135aeb04e7626))
- **debug,docs:** add LLDB/GDB pretty-printers, DWARF types, and CLI docs ([`7ee1560`](https://github.com/WRTH-HQ/jolt/commit/7ee1560871234a2fe2b457bee140e10d251dc16d4e323e1b6aad0dd22f0f2dbb))
- **cli,codegen:** add jolt bench and jolt test --coverage ([`4285883`](https://github.com/WRTH-HQ/jolt/commit/4285883687106a5d3cfab77bb9269694dfdc6bd3ee34a322b0c86fba244198c2))
- **cli:** add jolt doc API documentation generator ([`25665a8`](https://github.com/WRTH-HQ/jolt/commit/25665a8b27a418139e4d315946983cf28be2c5b16201ae04c39c7c7b14fbe267))
- **lsp,vscode:** add lint warnings, hover docs, and auto-imports ([`8ccce9c`](https://github.com/WRTH-HQ/jolt/commit/8ccce9c33c9d44f3e28bd1a7c37fe0923bb21b2689e49f3689d820e6ffd2b66e))
- **sema,cli:** add @deprecated attribute and warnings ([`eff74ae`](https://github.com/WRTH-HQ/jolt/commit/eff74aec0a4cd391a1bbc2a407813de52f1ae83cf6027a4a86e7019dbb663caa))
- **std,docs:** add Float constants and align std docs ([`60f4920`](https://github.com/WRTH-HQ/jolt/commit/60f49204002db0e77604eb660422daa59c75688a077ab8194df6b5e443563799))
- **codegen,cli:** add LLVM PGO flags and wasm32/wasm32-wasi target support ([`36f13a8`](https://github.com/WRTH-HQ/jolt/commit/36f13a80e5c1f8e1074f658943adde5b61ed6ed4dd8efd515933b8f2e095a86a))
- **cli:** add test listing, --failed, --slowest, and pass cache ([`0239fe3`](https://github.com/WRTH-HQ/jolt/commit/0239fe342bb2325d4a37fbfcc900cd797e610fcc62b98945066770c6dd35a433))
- **sema,cli:** add warning severity and jolt lint command ([`53fcc82`](https://github.com/WRTH-HQ/jolt/commit/53fcc82a2319efe237228b06031f0b02906cc28a026d7ca35f357fc01b6b9bbc))
- **runtime,codegen:** add multi-frame crash stack traces in debug builds ([`fa30332`](https://github.com/WRTH-HQ/jolt/commit/fa303329fa5ed194782c30e4c9ab6c7348ec7e94f16f1ec04d9511fd49eab0a1))
- **cli:** add --json diagnostics and jolt fix auto-apply command ([`2f247d2`](https://github.com/WRTH-HQ/jolt/commit/2f247d208caf7a813989ea19dc7c6526a6cc8b914b890f5ebb26c9c12162359f))
- **cli,std:** add shared ANSI color layer and TTY-aware diagnostics ([`dcc398a`](https://github.com/WRTH-HQ/jolt/commit/dcc398a162572e6ba65343fb8fbbe6e605792ebb9e1d279e36569b0e089627c6))
- **website:** redesign site in minimal editorial style ([`6f37917`](https://github.com/WRTH-HQ/jolt/commit/6f3791778b62181199eebd9637b338e776991cf92e009ef56638e83f67e41ab7))
- **compiler,std:** add built-in Error interface in prelude ([`535ae6a`](https://github.com/WRTH-HQ/jolt/commit/535ae6a0121b1ec08acce64d0f25b84d27f4d8f788db538664d86157b74eaa93))
- **std,compiler:** add Noun.verb APIs across standard library ([`2eec886`](https://github.com/WRTH-HQ/jolt/commit/2eec8866fe0a25265f6ae2f4533410568987bb78f6ec60562991b7c5d8e757ac))

fix:
- **runtime:** preserve Win32 LastError across TlsGetValue calls ([`f4af9ef`](https://github.com/WRTH-HQ/jolt/commit/f4af9ef324217df83d935c20416a493a4224805049d6d3d1972598549c6644b8))
- **sema:** restore generic class instantiation and cap instantiation rounds ([`c492a42`](https://github.com/WRTH-HQ/jolt/commit/c492a42eaec04f8430c6002c0a4de90b6db85358f669658737754910690c0663))
- **sema:** guard generic class instantiation against type parameters ([`1651867`](https://github.com/WRTH-HQ/jolt/commit/1651867c8193e807cda6eb7f1f1e344a68b663d7522931d6f51b542fca0f3050))
- **sema:** check static member and class/enum calls with typo fixes ([`018dbb3`](https://github.com/WRTH-HQ/jolt/commit/018dbb36b5ede523b72cc51678cc1af79fccc0b08f943deb54e9bbf550c20a80))
- **website:** hide syntax runner terminal output until Run is clicked ([`f81391d`](https://github.com/WRTH-HQ/jolt/commit/f81391d9be1b80cb3047f92af09b64371a9a5ec37dda908d3f5372f2885438a4))
- **website:** lock docs scroll shell so nav, sidebar, and TOC stay pinned ([`eb8772b`](https://github.com/WRTH-HQ/jolt/commit/eb8772bad6aacce7e0c8d47b4f42320fa5da754e29e317561bb4f2ae705a18d4))
- **website:** harden sticky docs sidebar and TOC across viewports ([`9cfaa20`](https://github.com/WRTH-HQ/jolt/commit/9cfaa20c7ff402646e5473a47c53156a8be6aec831b1cd8429d96d7d296b0a61))
- **website:** keep hero headline on two lines and simplify copy ([`379d82b`](https://github.com/WRTH-HQ/jolt/commit/379d82bacca0fb43ffca70f2b2401fc0ca0ff786f6edb69066a6f6a87c0b4f23))
- **core:** inherit isolate owner before enqueueing child tasks ([`29ff4ba`](https://github.com/WRTH-HQ/jolt/commit/29ff4ba7050019ccce3d69f6255c40ca28a2fa4af43d592e02dfcd792fc1f0e0))
- **core:** use per-thread TLS for box slab freelist ([`d24b70f`](https://github.com/WRTH-HQ/jolt/commit/d24b70f5c237899e52e80324d240b6f6c6e5929044777fcbfb76afeffcb16b83))

perf:
- **codegen:** add intra-procedural range prover for bounds, shifts, division, and overflow ([`c64db4d`](https://github.com/WRTH-HQ/jolt/commit/c64db4dc635208722df40c017c3970c9a0b5a1c8d5585c3f59152cc26c7e0106))
- **codegen:** generalize zero-niche layout for optional handles, closures, interfaces, and structs ([`c2a1a6d`](https://github.com/WRTH-HQ/jolt/commit/c2a1a6db1a0fd99d4a0cbdf3a10c7e862c0df7833864a0c7d8d7324b0610d497))
- **runtime,http:** batch scheduler wakes, O(1) abort, direct HTTP/1.1 ([`e022ee8`](https://github.com/WRTH-HQ/jolt/commit/e022ee80e2b9747b0a4c989282a6628b9c94aff0dcc8fc3510e836b25ac4596c))
- **core,std:** O(1) Map/Set delete, slab arrays, join, regex ([`20d0536`](https://github.com/WRTH-HQ/jolt/commit/20d053605346a8078dea03eb8c8b35c1b87e5ac5fa6fc8c4d5aa914d0830be1a))
- **compiler,core:** LTO, SSO eq, cold checks, BCE ([`c0abe2f`](https://github.com/WRTH-HQ/jolt/commit/c0abe2f2251a5454a0709d8c7e8bc7a5002ca7c18ea21d4739d1ef0a42acd643))
- **codegen,core:** add compact typed Box, chunked TLS slab, and inline pop ([`5b56080`](https://github.com/WRTH-HQ/jolt/commit/5b56080744a08f8417c66ea7841749638b22473d035a35a58b5d60bcff4504a8))
- **compiler,core:** add ownership attrs, cttz, and versioned affine BCE ([`c1ae51a`](https://github.com/WRTH-HQ/jolt/commit/c1ae51a4c08ce71b827dc165a7b3b8ffa8027f5a9358d5365483e37030c90b95))

refactor:
- **compiler:** deduplicate helpers, clean imports, and refine empty-branch lint ([`7fa7323`](https://github.com/WRTH-HQ/jolt/commit/7fa7323fb4407bed1f058c555a4675f1b439fd73078cbf50e325947098c18f74))
- **bench:** use built-in Error instead of importing HttpError ([`0f18327`](https://github.com/WRTH-HQ/jolt/commit/0f18327b23a52121775085f1c69aa451289c8aabaee4304b31807f0c4a4898b1))
- **compiler,std:** deduplicate Error checks and inline Noun.verb bodies ([`e85d777`](https://github.com/WRTH-HQ/jolt/commit/e85d7774a149de048a56beb43fbd302ebe029561630a34fa83fa5ec035bf2f83))

docs:
- document sanitizers, doc-tests, std/iter, musl targets, and jolt audit ([`f49f267`](https://github.com/WRTH-HQ/jolt/commit/f49f267b01b543fe817fef54f4e5789bcc83df9b2f0267ebe94b05c6cc42970f))
- cover Ansi, WASM, PGO, bench, coverage, and @deprecated ([`df3b766`](https://github.com/WRTH-HQ/jolt/commit/df3b76647a680c1b68c91c1274e6e13d182fd089df490f54e8fefeeada21c932))
- add TypeScript gotchas and Noun.verb quick reference ([`0a26f0d`](https://github.com/WRTH-HQ/jolt/commit/0a26f0da6fd6f2254287c0fc3f3aa5e1f1031bdd7be289a6b04d0482f514299d))
- **website:** tighten hero tagline copy ([`59f2eac`](https://github.com/WRTH-HQ/jolt/commit/59f2eaca4418b36a9c66b4983e87ebd571464480f9fa258db035850267642106))
- **docs,cli:** fix std permissions, stale API names, and repo URLs ([`6c54d46`](https://github.com/WRTH-HQ/jolt/commit/6c54d46388ae6dcd3c7217e893b40aa188122c8d825f97544d0b52a75fe476b7))
- **examples,docs:** use built-in Error in examples and std guides ([`69c87a4`](https://github.com/WRTH-HQ/jolt/commit/69c87a4dc5c4c0d1828a75950ae7c7cd3a0d6775426f6a2d59fe3cdd8ab7dafc))
- **bench,docs:** migrate benchmarks and guides to Noun.verb ([`4042b81`](https://github.com/WRTH-HQ/jolt/commit/4042b81e539d86777e5a00e9d7372ec9a8cb77d93ea9214ede6a3fda515bf063))
- **website:** refresh benchmarks after Waves 1-3, add per-tier podiums ([`b46f0d0`](https://github.com/WRTH-HQ/jolt/commit/b46f0d0ace604d8cfc812111fa1514225a2d3e5be1f711a91d02020a364b855e))
- **website:** update benchmarks, drop Node.js ([`3c98ce0`](https://github.com/WRTH-HQ/jolt/commit/3c98ce0ede0bc81efbc5cd188296e7251d80cdd449c6aa054838d89c5e285f44))

chore:
- **build:** unify version source and auto-sync prelude ([`b08cc73`](https://github.com/WRTH-HQ/jolt/commit/b08cc731c2ec84e4264d664094856b513879e390f06fa7ff68f17e949f077816))
- **bench:** add Jolt, C, Rust, and Go benchmark suite ([`e6dc31c`](https://github.com/WRTH-HQ/jolt/commit/e6dc31c18356efc0a6f82112171de196a2efaef3a99a9d5083c38cb069fc40da))

other:
- **website:** switch to mono-first IBM Plex Mono typography ([`17b460e`](https://github.com/WRTH-HQ/jolt/commit/17b460eaebea266d5d8c8273adfc81e6ebe79ceb02cae96a5e004f8794f2c8d9))

**Full Changelog**: [`v0.8.8...v0.8.9`](https://github.com/WRTH-HQ/jolt/compare/v0.8.8...v0.8.9)

## v0.8.8

Release v0.8.8 includes 8 features, 3 fixes, 2 refactors, 1 CI update: add @target conditional compilation; add blocking() and bounded thread pool; support try on optional T?.

feat:
- **compiler:** add @target conditional compilation ([`f01b058`](https://github.com/rink3y/jolt/commit/f01b058e591b62e63c481bce242ff0a721989d0879d8d9a3b5754c7f86562d2a))
- **concurrency:** add blocking() and bounded thread pool ([`6ec5a21`](https://github.com/rink3y/jolt/commit/6ec5a21e22360dfed61342b7b53dc3c90b9df0d540ea99f6648220652e844b3a))
- **errors:** support try on optional T? ([`e9ffbeb`](https://github.com/rink3y/jolt/commit/e9ffbeb96cba3bb2c0532cf00a0d34d84121c6635c9f262d60f8ff2c31582e2d))
- **math:** add arbitrary-precision BigInt ([`9d928bb`](https://github.com/rink3y/jolt/commit/9d928bb594cbb4afc379d964015fa292162a08c966675842162e74830befefd3))
- **types:** add i128 and u128 primitive integers ([`c0ff06f`](https://github.com/rink3y/jolt/commit/c0ff06f42634e7bcb45d6634204ad32ba496ef0019403e049a280d03e8909098))
- **website:** keep homepage terminal idle until Run is pressed ([`1f54698`](https://github.com/rink3y/jolt/commit/1f546987597760847fb6df05b232b353201cd781674cef8b4e94c01de3788323))
- **website:** add benchmark workload explorer and trim changelog ([`1c94d26`](https://github.com/rink3y/jolt/commit/1c94d26ec927a1d20dbff43503999a6e25b660a8518fcd95752ec1ede3ece4f6))
- **website,docs:** add static website, logo, and refresh README ([`a051db3`](https://github.com/rink3y/jolt/commit/a051db3c3d00cdc5441eb29b78b26b131e9dc3a760fcd6ce76e054a08d807236))

fix:
- **build:** use bootstrap compiler stdlib during stage 1 ([`a0175b2`](https://github.com/rink3y/jolt/commit/a0175b2b58af7b8d3c67cd6260abace355a6e52b1764dc10eb0f25cbc63f1b71))
- **website:** harden Cmd/Ctrl+K search shortcut and modal escaping ([`85c7946`](https://github.com/rink3y/jolt/commit/85c79468ed36ade4e517dda5841faeb4e4e2ae67d94d0e76591aa5bab4c3779c))
- **website:** strip leading markdown nav bars without arrows ([`5cb2f9b`](https://github.com/rink3y/jolt/commit/5cb2f9b18d0a176afbd54d28a196f2370c8acfce88a9fa0856708cd2e961965b))

refactor:
- **math:** simplify BigInt API naming ([`122eb87`](https://github.com/rink3y/jolt/commit/122eb8771de610d8c11d21fbc14831775e5d5986028fe87783fc77faf967f9b1))
- **docs:** organize docs into section folders for auto-discovery ([`eda8432`](https://github.com/rink3y/jolt/commit/eda84327ee8083a0332ccb79f17783ca1682b0e2bcd99abae24661cc2567e7ec))

test:
- **math:** cover all integer widths in BigInt constructors ([`7665ee6`](https://github.com/rink3y/jolt/commit/7665ee6bf3d627cdfd04b19c22a74c227a8e3beb590f8c36657cb3d8fe451194))

docs:
- structure language guide with clear subsections ([`cf17564`](https://github.com/rink3y/jolt/commit/cf17564f1da5b1e4ca27edebac92c740eb5e82624175268a5e8c3004ffd4df96))
- drop trailing next-steps and stub sections ([`e085e65`](https://github.com/rink3y/jolt/commit/e085e656c6d6fcdbae498b38cbf376297031f3153b34ba68077b6132878c2445))
- rewrite guide as standalone Jolt docs ([`230e1bd`](https://github.com/rink3y/jolt/commit/230e1bd1c1ecdfebc8f274f1bc28468bd11abfe4697dbdc3d7bd38be07c1ae52))
- simplify README layout and cut filler tables ([`980a751`](https://github.com/rink3y/jolt/commit/980a751bc818549ce1f72191ec6e4d611c322b1a7b0b56b201896355ac60d13f))
- remove pinned version number from README ([`f0c59c7`](https://github.com/rink3y/jolt/commit/f0c59c715f8809bdaf60c426e27cd5c8f8527f85d7d9cbbd11252c440836e3fa))

ci:
- **release:** skip releases and CI for docs and website-only changes ([`7b9841e`](https://github.com/rink3y/jolt/commit/7b9841e408c3529e813bbf044d68630ace7661cf4a8481fe69b9a6b317fd9983))

chore:
- **website:** remove footer links and tighten footer padding ([`66f6b8b`](https://github.com/rink3y/jolt/commit/66f6b8b7cb6b619ecb523cfeabc793d6c76eae6a3c51fd10c63ba52c32f7a5ec))
- **website:** trim benchmarks page clutter and label latency percentiles ([`13e8763`](https://github.com/rink3y/jolt/commit/13e8763aa4eefe9d4441c70f798e5ff8c40dc593c484f78a82812f03a8896707))
- **website:** trim changelog intro and remove repetitive stat copy ([`d098d07`](https://github.com/rink3y/jolt/commit/d098d07d7c5e460ba4465c5f3a3ec83cfc047c3b0145ea3e497399a329cc0680))
- **website:** remove redundant Stdlib link from header and footer nav ([`61b5706`](https://github.com/rink3y/jolt/commit/61b5706844b1f77380feca9075327fe6141183a49914852fb35873dd1afeaf70))

**Full Changelog**: [`v0.8.7...v0.8.8`](https://github.com/rink3y/jolt/compare/v0.8.7...v0.8.8)

## v0.8.7

Release v0.8.7 includes 5 features, 2 fixes, 15 performance improvements, 3 refactors, 4 CI updates: add semver registry, publish, check cache, and VSIX; add TimeZone, ZonedDateTime, calendar math, and WS tests; add embedded files, radix, getter borrows, generics.

feat:
- **cli,cache,lsp:** add semver registry, publish, check cache, and VSIX ([`1b70fa9`](https://github.com/rink3y/jolt/commit/1b70fa95dd6b8dbef7de277cfe6901ea18c9cebc4bec9533b7dff5099ea1329b))
- **std:** add TimeZone, ZonedDateTime, calendar math, and WS tests ([`3065e2d`](https://github.com/rink3y/jolt/commit/3065e2dd87bc36e14841688dd8214914cf2ccfaaee4d327c5e9f7378783cff8b))
- **compiler,core:** add embedded files, radix, getter borrows, generics ([`9949d8b`](https://github.com/rink3y/jolt/commit/9949d8beed05138dbda7a4e3613915aa54b403c10763c3ff946ba76a19e403df))
- **lsp,vscode:** add member symbols, preferred quick-fixes, tasks, and DWARF debug command ([`46851ee`](https://github.com/rink3y/jolt/commit/46851eea3c318068f62233a553cae8ae39ebe4cb5a9acd5ce10d4d3eae97d6a1))
- **sema,codegen:** add lazy view join/search, mut view returns, class compare, caller error spans ([`77a9bc4`](https://github.com/rink3y/jolt/commit/77a9bc4b119cb05811c82bff3cd8c591f747ae3ca9b9858cdbf84e273264cf0c))

fix:
- **ci:** restore apt recommends for arm64 cross CRT sysroot ([`964a11a`](https://github.com/rink3y/jolt/commit/964a11a717b5b8d54dee52a1e4dd13aafbc6f522adb0565d067ed07cbbbb1afe))
- **codegen,sema:** handle optional array pop/shift and check library top-level ([`acc49fa`](https://github.com/rink3y/jolt/commit/acc49fa152e8c22eba168f0823c458c8e67a11e13ed7569c9e98bba220affe87))

perf:
- **codegen:** elide string retains in map keys, fields, and indexing ([`ec6abb3`](https://github.com/rink3y/jolt/commit/ec6abb31c4ad6085ede5da6f960c0a4cbf9462220c954be13e88ea9ae33e4807))
- **codegen:** add canonical loop bounds-check elimination ([`34010fd`](https://github.com/rink3y/jolt/commit/34010fd728856bf2f3d1c4d1a41a5f7bec2503c77eddbaafebecd7ae70cb5514))
- **codegen:** elide COW uniqueness check on unique local arrays ([`71f567f`](https://github.com/rink3y/jolt/commit/71f567faba6f0a8b7c1de3d73030251b3dcd1463492f2a925cf1699165c3c28d))
- **codegen,core:** use InitialExec TLS model and tune channel spin yield ([`3544673`](https://github.com/rink3y/jolt/commit/3544673473a65b30a58546764727b12e7a9aa3e04da0db369bdfb7a3260ac54a))
- **std:** add buffered SSE writes, single-pass HTTP/1.1 parser, and BufReader ([`ab8fb79`](https://github.com/rink3y/jolt/commit/ab8fb793ecb7f3cb537c718c85f4dd64630b8319a02311d8523aaf7e42705ab6))
- **core,std:** isolate channel lock, direct ring ops, interleaved Map/Set ([`99646fc`](https://github.com/rink3y/jolt/commit/99646fc922e528211311aeda2a14ae6b07824dbd57dfeaaa3ec3d9c074232e65))
- **codegen,core:** add native LLVM TLS, borrow attrs, and member TBAA ([`3c6fb4c`](https://github.com/rink3y/jolt/commit/3c6fb4c504d17ab49bf4bb52e5e54243943d2f9ada6c3d462cdfff4cdd66fee7))
- **codegen:** direct integer length casts for BCE and release strip-all ([`c093aae`](https://github.com/rink3y/jolt/commit/c093aae5c20e407514f88fce7c08404a2d805cc5eab9458914694f6bcdad36fa))
- **http:** cursor H2 framing, cached HPACK Huffman, zero-copy WS/SSE/HTTP1 ([`4cb9557`](https://github.com/rink3y/jolt/commit/4cb9557b4ad037717e0b890f699021b04baaaf20738113d43e1e373079db613f))
- **std:** pre-multiplied regex DFA, pooled zlib streams, zero-copy UDP/SHA256 ([`674b28c`](https://github.com/rink3y/jolt/commit/674b28c0a1ba32672e141d1f15cf0cdd4e651187c2dc1bb064558d472bda2884))
- **std:** zero-copy file/text I/O, buffered stdin, unboxed collections ([`87f970c`](https://github.com/rink3y/jolt/commit/87f970cf59a443460d418802171c71f67f06885bf39b4c9e446b95fbd41c40e3))
- **core:** expand TLS slab, split busy counters, lock-free channel recycle ([`423d128`](https://github.com/rink3y/jolt/commit/423d12838adeaefb95fdef371bc8c2cf5d89f3bccf4239cab502942fec0b15a6))
- **codegen:** add LLVM IR contracts, scalar TBAA, and ELF sections ([`dcbf2de`](https://github.com/rink3y/jolt/commit/dcbf2debf7836d429b806776f2746ec8158c167cc323028f9327cf8eee509cd2))
- **core,json:** zero-copy JSON stringify, fast reader, and batched split ([`887db69`](https://github.com/rink3y/jolt/commit/887db69537695f30006e3069c2832f02739971a63564577a0fce1bcedf58e261))
- **compiler:** cut frontend 4.1x and dev multi-CGU 7.6x ([`bd779d3`](https://github.com/rink3y/jolt/commit/bd779d33a3424183668c2754122800567435868e7ee230fabeea55e8fe83e31e))

refactor:
- deduplicate opt walker, array push IR, and helpers ([`6a0dc99`](https://github.com/rink3y/jolt/commit/6a0dc9940e971d1be0bc9af8f8f04db8df3b194e9bad28422be3347699a2e379))
- **cli,time:** replace tar shell-out and simplify control flow ([`1add2a7`](https://github.com/rink3y/jolt/commit/1add2a777fd9f78a529e380ac93238aab1ca583e0b5caaacd65b8dec8a3d9b74))
- **std,core:** remove temporary v0.8.4 bootstrap shim ([`927679d`](https://github.com/rink3y/jolt/commit/927679def282cbfffae56c143d051c77a1abfcc0133c28abe955d3a599d10232))

test:
- **runner:** update expected stdlib_anomalies count to 14 ([`9bf20f1`](https://github.com/rink3y/jolt/commit/9bf20f1af30139914b821d10705c0ff3042b2388ede553bf6a05f6f93c9f73de))
- **runner:** expect 6 tests in http_net_concurrency suite ([`db13aba`](https://github.com/rink3y/jolt/commit/db13aba5fb8c9f03b081db8f35fdbe0c9530bcb793e1696cd9f13cf615a1d8e7))

docs:
- **roadmap:** remove completed view, compare, and library diagnostic items ([`6e9c811`](https://github.com/rink3y/jolt/commit/6e9c811bec30277ee390e3ff6c8bf49904dfec676aa2f948eb0dbc7a5bffd9ac))

ci:
- build cross-target test suites in debug mode and parallelize emits ([`f2a56ca`](https://github.com/rink3y/jolt/commit/f2a56cad7151d65b2dd39624a7eef28b97c9a7e9a9a552039261d2d5205f9ce1))
- add macOS/Windows conformance checks and RELEASE_PR_TOKEN support ([`37e6280`](https://github.com/rink3y/jolt/commit/37e6280b19a8d86e751191e4753f908a40161cd088f8704e4b55515c0aff0e76))
- run native macOS/Windows test suites with memory checks and add job timeouts ([`9ca3cf9`](https://github.com/rink3y/jolt/commit/9ca3cf9a17d5ca8c3f21260e0a4f81d0af7bdce2a6b15fd23eda470d0d17e5c2))
- **release:** tag after builds pass and add concurrency stress ([`2202244`](https://github.com/rink3y/jolt/commit/22022442ca5d7e09201d5739b48115d636618af1e8c3d4774a590745832da3bb))

**Full Changelog**: [`v0.8.6...v0.8.7`](https://github.com/rink3y/jolt/compare/v0.8.6...v0.8.7)

## v0.8.6

Release v0.8.6 includes 1 fix: eliminate WAITER_BUSY deadlock and popRunnext stuck race.

fix:
- **runtime:** eliminate WAITER_BUSY deadlock and popRunnext stuck race ([`b86641d`](https://github.com/rink3y/jolt/commit/b86641db4eaa1967a7af2f9ea4d06c2c3d4541cdd887c8576541e027aa6e14d2))

docs:
- **changelog:** update v0.8.5 notes with runtime deadlock fix ([`8d989c4`](https://github.com/rink3y/jolt/commit/8d989c406ff6556fc891450bd5521aac93c0cc6b836eebb8867c5234ec604f83))

**Full Changelog**: [`v0.8.5...v0.8.6`](https://github.com/rink3y/jolt/compare/v0.8.5...v0.8.6)

## v0.8.5

Release v0.8.5 expands the standard library with `Reader`/`Writer`/`ByteBuffer`, symlinks, `File.chmod`, DNS and Unix sockets, `Pbkdf2`/`Hkdf`/`X25519`, and HTTP `Multipart`/`Static`/`Router.static`, alongside async function values, narrowed `Result` inference, and an upgraded `std/test` runner. It also delivers a three-phase compiler and runtime performance overhaul—adding bitcode core inlining, SwissTable `Map`/`Set`, regex DFA, lock-free await/abort, `runnext` scheduling, O(1) reactor waiters, zero-copy HTTP, and an opt-in `--cpu` build flag.

feat:
- **compiler:** support async function values and narrowed Result inference ([`88402b2`](https://github.com/rink3y/jolt/commit/88402b2ae80caabff53af8ecf712bb1259788351f7abcafeeab3dcb07e790edb))
- **test:** upgrade std/test, jolt test flags, and anomaly suites ([`063e288`](https://github.com/rink3y/jolt/commit/063e28832462805252a9fd39053e185f3312cc9e7804cfc79129a0ea37535073))
- **http:** add Multipart, Static, Router.static, and leaf imports ([`e61aeed`](https://github.com/rink3y/jolt/commit/e61aeed7e11313d0ceffa55120bb7fae6cf6f9f5c8d4146153231adc3f91f3ba))
- **net,crypto:** add Dns, Unix sockets, Pbkdf2, Hkdf, and X25519 ([`36a65c2`](https://github.com/rink3y/jolt/commit/36a65c257e5dd3aed3fffd477f33a1af04f7d77c395e57c40951b33723b78e9d))
- **io,fs:** add Reader/Writer/Io, ByteBuffer, Symlink, File.chmod ([`8879b80`](https://github.com/rink3y/jolt/commit/8879b80a93763f0a8f66b2b7495f53bfdfdc8788bc05b6da805892665b1ed162))

fix:
- **runtime:** eliminate WAITER_BUSY deadlock and popRunnext stuck race ([`b86641d`](https://github.com/rink3y/jolt/commit/b86641db4eaa1967a7af2f9ea4d06c2c3d4541cdd887c8576541e027aa6e14d2))
- **std,core:** use jolt_array_remove_at_addr in prelude for v0.8.4 bootstrap ([`60b44c2`](https://github.com/rink3y/jolt/commit/60b44c2b14048eafbc40c5c223e6af62e3fb3a6f835992a54eefaf02d956260b))
- **http:** require RFC 2046 boundary delimiters in Multipart ([`ff7e5cf`](https://github.com/rink3y/jolt/commit/ff7e5cfd2d600c11ff0af3cc25cd069ebea5d2cc3929e335644f7201f1b34501))
- **sema,codegen:** infer Result generics and fix isolate(fn) crash ([`cceeb69`](https://github.com/rink3y/jolt/commit/cceeb69c4c22c424921168e3e9c80307f67aeb6afd3e0d59d836312024afbc81))

perf:
- **runtime:** add runnext LIFO slot, lock-free await, fast channels, box slab ([`7ab431e`](https://github.com/rink3y/jolt/commit/7ab431e402a6ebc6052e7844de80420ed62b82e1aaab9a4d80cf77b037a6fc79))
- **runtime,http:** lock-free abort, O(1) reactor waiters, zero-copy HTTP ([`ae9ddfa`](https://github.com/rink3y/jolt/commit/ae9ddfa12ecc53283bfdbf100fae7d070f302f104b8e22b382982bb5abafa479))
- **compiler,std:** inline core bitcode, SwissTable, split fusion ([`2af7e5e`](https://github.com/rink3y/jolt/commit/2af7e5ed370bb89d36ae33332b28d213f1e838d6cbd4b9b70bfc27480fc99262))
- **runtime,std:** optimize split, number parse, casing, RC, UTF-8, HTTP ([`48d772f`](https://github.com/rink3y/jolt/commit/48d772f6396e6c19e99574e9d73040766efddf4d9ac2986eea6829685143085e))
- **codegen,io:** memcpy plain array clones and direct-read File/Io ([`98ba5d0`](https://github.com/rink3y/jolt/commit/98ba5d06f99bd06a77afe2859a0c1bd5db4b02157849f49805070d62cc8fdf2d))
- **runtime,std:** add regex DFA, per-channel lock pool, and u32 Map slots ([`60a8b04`](https://github.com/rink3y/jolt/commit/60a8b04d0b03a5b3f92ac101aee9cedecd7961522f16bcb0aed2ddb896248619))
- **runtime,std:** optimize regex VM, channels, and Map/Set delete ([`a1fd846`](https://github.com/rink3y/jolt/commit/a1fd8467396bab5e5f6552808d8b524cf44d574c7a961e43c12883980c8ab4e1))
- **compiler:** fix quadratic Map/Set delete and module lookup ([`b538a74`](https://github.com/rink3y/jolt/commit/b538a745487bac4033ff3830c312b49dd0a1c2566caf3cd9a710c58f4a3d064a))

test:
- **compiler:** add fuzzing, fmt idempotence, and soundness suite ([`1b51c20`](https://github.com/rink3y/jolt/commit/1b51c2057470c216575845cfd06f77550c8311103ee82c1e93609896e6d4cb6a))
- **concurrency:** expect type-mismatch for async closure in void callback ([`a01d890`](https://github.com/rink3y/jolt/commit/a01d890997c36a18ff253ea90130d1524e4c53d6767c0acb54401ff7aa3bdf66))

docs:
- **cli:** document --cpu build flag ([`3ac8c55`](https://github.com/rink3y/jolt/commit/3ac8c5537b63d643070abac83a81dbd8d855e2927882b5b4a04dfd15f75f1c1d))
- **test:** document upgraded std/test API and jolt test flags ([`780ad1a`](https://github.com/rink3y/jolt/commit/780ad1a6904400703fff916b7d78a83b867fe32e32c49438f0e205f6be7600c4))
- **std:** document new io, fs, net, crypto, and http APIs ([`f32e15f`](https://github.com/rink3y/jolt/commit/f32e15ffa9a03d8f261b2ef2ec319c6536e6a17aaeea553b668cb87227e9ab8c))

**Full Changelog**: [`v0.8.4...v0.8.5`](https://github.com/rink3y/jolt/compare/v0.8.4...v0.8.5)

## v0.8.4

Release v0.8.4 includes 3 features, 2 performance improvements: add prepareRename, signatureHelp, inlayHint, and semanticTokens; add workspaces, transitive deps, update, tree, and watch CLI; add std/cli, std/log, HTTP Router/Cookie, and fs walk/createTempDir.

feat:
- **lsp:** add prepareRename, signatureHelp, inlayHint, and semanticTokens ([`5c8fc9f`](https://github.com/rink3y/jolt/commit/5c8fc9fa008ea65a34619b7c7a7d52a1fc041291582860a4febac9c14a2accfc))
- **pkg:** add workspaces, transitive deps, update, tree, and watch CLI ([`0f630bb`](https://github.com/rink3y/jolt/commit/0f630bb5e43c0e91c82296387ddc01777dbadba4f58f9f50890adf26f5164ee1))
- **std:** add std/cli, std/log, HTTP Router/Cookie, and fs walk/createTempDir ([`83d76fa`](https://github.com/rink3y/jolt/commit/83d76fa35dfdc39677a9abf9ca796360b03701901f0fc7efcfcfff233fd3eb9f))

perf:
- **http,codegen:** zero-alloc Router/SSE/H2 framing and hard-linked cache ([`298d91c`](https://github.com/rink3y/jolt/commit/298d91c8e9f4b0249391f42612329edc5fdf8b5575c28b03c89c93416b185789))
- **codegen:** emit in-place Array.fill memset and per-CGU IR cache ([`4c836c0`](https://github.com/rink3y/jolt/commit/4c836c0bfa45602e58a328af97cbf7acfe0d97f87aa7be4d7e7d900357c246b1))

test:
- cover per-CGU cache hits, workspaces, update/tree, watch, and LSP DX ([`e3e50d3`](https://github.com/rink3y/jolt/commit/e3e50d390a093400cd4ef1dffbdac004c0c181fcba23e2ffe725b0ad871546be))

docs:
- document std/cli, std/log, Router/Cookie, workspaces, watch, and LSP ([`c7bc236`](https://github.com/rink3y/jolt/commit/c7bc2364e86f9f3064d59a424006f586c95eb5e4503eff44f881976294dca762))

**Full Changelog**: [`v0.8.3...v0.8.4`](https://github.com/rink3y/jolt/compare/v0.8.3...v0.8.4)

## v0.8.3

Release v0.8.3 includes 15 features, 2 fixes, 5 performance improvements, 2 build/toolchain updates, 8 refactors, 3 CI updates: add AES-256-GCM, Ed25519, and native SHA-512 fast path; add native TLS/H2 server and flatten socket fast paths; add pure-Jolt HTTP/2, HPACK, and TLS ALPN support.

feat:
- **crypto:** add AES-256-GCM, Ed25519, and native SHA-512 fast path ([`76793ef`](https://github.com/rink3y/jolt/commit/76793ef0c69f02f74653334f2f4092169cd2f252d20fcb185d1a8733125d9156))
- **net,http:** add native TLS/H2 server and flatten socket fast paths ([`2ff8f43`](https://github.com/rink3y/jolt/commit/2ff8f439e8c1be5fb31a09fe9d4d6ffb98f9931dbc6e15945f0c480021802673))
- **std/http:** add pure-Jolt HTTP/2, HPACK, and TLS ALPN support ([`e05d803`](https://github.com/rink3y/jolt/commit/e05d803f46fe16f5e5ae117512fc88dd65f2036cc9db64763e3920b444f037e0))
- **std/http:** add streaming responses, SSE, auto-gzip fetch, and WebSockets ([`9dfef14`](https://github.com/rink3y/jolt/commit/9dfef14f0146950254fbab989da19da94c6ad124ea65c3cd87db81aef535d865))
- **std/compress:** add pure-Jolt deflate, zlib, and gzip codecs ([`534c6e0`](https://github.com/rink3y/jolt/commit/534c6e0c516e12bd9964d0dd8ac2e72f4f83911779f7d1799faf3383b5b8454e))
- **std/net:** add async UdpSocket and persistent TlsStream ([`f76dd22`](https://github.com/rink3y/jolt/commit/f76dd2268eecdbb9701a8c2836bdbb84f3b05dc24d23394559572a0c2a6e4337))
- **std/time:** add UTC DateTime, ISO-8601 parsing/formatting, and HTTP dates ([`68280f4`](https://github.com/rink3y/jolt/commit/68280f4aacd5585ef0530e172aed6d074f8a1e5590bfe37784b6ee0a2d80d808))
- **std/os:** add async-signal-safe OS signal handling and graceful shutdown ([`7c5fdc3`](https://github.com/rink3y/jolt/commit/7c5fdc3114b543847abf5f78193b237c8ef853fac92ab1dec82d6a09a483aeae))
- **channel:** add non-blocking trySend and tryReceive ([`c1cd5c1`](https://github.com/rink3y/jolt/commit/c1cd5c18e7b82f0458ea9b337104d200ff9baf221a756f30fd630aa75c617b8f))
- **std/crypto:** add SHA-512, HMAC-SHA512, Base64URL, constantTimeEqual, and uuidV4 ([`d8a8763`](https://github.com/rink3y/jolt/commit/d8a8763bd555a4304b7be2481771a9a030d2498c2903cdfbcb04852a81b6e2a6))
- **std/os,process:** add env mutation, dirs, cpuCount, status, spawn, and Child ([`0d735b3`](https://github.com/rink3y/jolt/commit/0d735b31ceb12b5b1a8e9df9009fb89dd22190ee72ad2af1b001cbd610c5463a))
- **std/http:** add serveAsync, keep-alive, redirects, timeouts, and binary bodies ([`8c6599a`](https://github.com/rink3y/jolt/commit/8c6599a1a299ae73fc0748f8d786a71fb3a9775419d17164aafac37986c35d2a))
- **std/fs:** add streaming File handle and core file ops ([`668b085`](https://github.com/rink3y/jolt/commit/668b085726717c437f6b11287100343ec32912d06010bc64e639464fb9d96e45))
- **link:** bundle LLD and CRT sysroots for zero-GCC linking ([`34d5ee4`](https://github.com/rink3y/jolt/commit/34d5ee420be05ef454438a6f094fbfc0e95080fb806e984fca3b97f47d5a132a))
- **cli:** add jolt upgrade and polish colorful installers ([`f10ada1`](https://github.com/rink3y/jolt/commit/f10ada153f469f08d3945c6a5bc7986b1452c5e859a4418ed83d3dc3985cae3f))

fix:
- **darwin:** avoid probing unversioned libssl/libcrypto stubs ([`b98bd17`](https://github.com/rink3y/jolt/commit/b98bd176a4886b47c2cf2fadcfe28f77737a0c2263c37d55e0dc87b2ea03af21))
- **std/http:** avoid double-releasing HttpClient on concurrent fetch ([`7f1a122`](https://github.com/rink3y/jolt/commit/7f1a122c05dd04770e524d223eabfc6076ea234d0deeaf9d21acebbe71e42440))

perf:
- **core:** enable persistent EV_CLEAR kqueue reactor on Darwin ([`88391dc`](https://github.com/rink3y/jolt/commit/88391dcbad6c8bea187612e0eb5e9275f86703ecf7699f389f8922787cb7dfcd))
- **crypto,compress:** add native libcrypto and zlib fast paths ([`b6d7d06`](https://github.com/rink3y/jolt/commit/b6d7d069be876bfe4a9d34cc4d0b8ebe44312fa62e4a06c243103c1388edefd1))
- **net,http:** enable TCP_NODELAY and batch frame I/O ([`2159b06`](https://github.com/rink3y/jolt/commit/2159b06dd257652756c80ccc6a798b1d396d4ae2ad3c7dfd9ef1804073c204e6))
- **core:** use persistent epoll reactor and local task wakeups ([`de44d83`](https://github.com/rink3y/jolt/commit/de44d837280d92aacdc83b8896775571e55c6dfa7ab5ecfd5834b88f0389d08e))
- **std/fs,process:** use heap scratch buffers instead of large stack Array.fill ([`6bbd529`](https://github.com/rink3y/jolt/commit/6bbd529050330c51d407cbd54f36361edb070d6603f00c582229da88ac371716))

refactor:
- **std:** group Utf8, Url, TlsStream, and DateTime helpers ([`26cfc75`](https://github.com/rink3y/jolt/commit/26cfc7537dfe6c8caba8b81452bd86bf1f9d4eb2ae7dd5e58e8479ab2e31aaa9))
- **crypto:** group hashes and codecs under Sha256, Sha512, Hex, Base64 ([`a3d758d`](https://github.com/rink3y/jolt/commit/a3d758dc7c89bc9fe270ee8fcb165733f760780ae5200780ca16deae64c74935))
- **crypto:** group AEAD and Ed25519 under AesGcm and Ed25519 ([`1d45964`](https://github.com/rink3y/jolt/commit/1d45964c3c12af1787eb54b8c35ca62e7820026c227c379b4c5e33d9c6d6fc19))
- **net:** move non-blocking socket helpers off TcpStream ([`cd6fb13`](https://github.com/rink3y/jolt/commit/cd6fb13e7406fbd0d8811b5bd8d2582317929206016449cb75dc50e0a641290d))
- **std/http,net:** unify HttpClient and rename alpn to protocol ([`9c269f5`](https://github.com/rink3y/jolt/commit/9c269f543a845cda5641fd2de368fcf917e8b49e60e1a7103c27c972a57352f1))
- **std:** simplify new API names across compress, crypto, fs, http, net, and time ([`93a3e74`](https://github.com/rink3y/jolt/commit/93a3e74ebe46160237bc97bb16308f7c480a8a361a96c856628a2806fec12c28))
- **channel:** replace trySend/tryReceive with Result-returning sendNow/receiveNow ([`48b41d4`](https://github.com/rink3y/jolt/commit/48b41d4d47ebdec452e0d5c03c7427abdf21f018f4b870936503c6ac22c16ac0))
- **compiler:** prune dead exports and deduplicate helpers ([`2bce6a4`](https://github.com/rink3y/jolt/commit/2bce6a4eeafc09c6b8a6f715872959b94d273f4af094d8778378039f2be1818c))

build:
- set JOLT_STD_DIR to repo lib/std in Makefile ([`3e665a1`](https://github.com/rink3y/jolt/commit/3e665a12e0c885b31eff9c56ef6324e47cbe3c7d9d4ab4dc9b9d6d8ca9c425f2))
- **llvm:** upgrade backend and CI to LLVM 21 ([`d4dc50d`](https://github.com/rink3y/jolt/commit/d4dc50d8c210a1d9c87c2ac50eef7468d9d383fdf3ef4b671eea29a7194cb05d))

test:
- **std:** update tests for Utf8, Url, and DateTime static methods ([`b4b0d4b`](https://github.com/rink3y/jolt/commit/b4b0d4b43f4aab883529576a4ae37359a16faa63ea7e0e6dc4dc353a7fa96981))
- **crypto:** update tests for Sha256, Sha512, Hex, and Base64 classes ([`0a3c3f5`](https://github.com/rink3y/jolt/commit/0a3c3f510a4e5441690dbf90894552ba99a89083b5b14505368e0dd0be2f651b))

docs:
- rewrite README and docs in prose and remove inline comments ([`1181a6a`](https://github.com/rink3y/jolt/commit/1181a6aa7046ad1f7ad8f0c1313631c49fcaf32ae91b3ce36f5a69d86b37b6bd))
- add per-module std reference, clean book headers, strip example comments ([`c852158`](https://github.com/rink3y/jolt/commit/c85215814016a51db44e6a5768e7efd94802f490f380b8b88c051580cfa270ac))
- rewrite README and add structured documentation portal ([`17e4d2c`](https://github.com/rink3y/jolt/commit/17e4d2cb7385fcb7d8dfbb3439d0668c531d7a78262d2835c479b54665b8aaab))

ci:
- **release:** bump patch version for 0.x feat commits ([`6abe34a`](https://github.com/rink3y/jolt/commit/6abe34a051703755cd4e3208bec987780c26103f54100d2fa9009ac7d4b1740f))
- **release:** add automated release PR workflow and CI path filters ([`263fd86`](https://github.com/rink3y/jolt/commit/263fd86d339673a5a78f081a55c2ba3aba4bc7a0ef86b182554ee74e62851c8d))
- **release:** checkout repo in publish job for gh release notes-from-tag ([`96866f4`](https://github.com/rink3y/jolt/commit/96866f454d772cd849826020608dce25e137028846aebd92e4239091cd1570ae))

**Full Changelog**: [`v0.8.2...v0.8.3`](https://github.com/rink3y/jolt/compare/v0.8.2...v0.8.3)

## v0.8.2

Standalone bundled-LLVM releases for Linux (`x86_64`, `arm64`), macOS (`arm64`), and Windows (`x86_64`) now build, pass native verification (`--version`, `check`, `run`, `build --release`), and publish cleanly with `SHA256SUMS` on GitHub Releases. The compiler now guards unknown LLVM enum attributes (`kindId === 0`, such as `nocapture` removed in LLVM 21+) directly in `compiler/codegen/llvm.jt`, prefers `gcc` over MSVC `clang` on native Windows, and sets an 8 MB default stack on MinGW Windows executables.

fix:
- increase mingw stack size and prefer gcc linker (f262db0)
- skip unknown llvm enum attributes on llvm 21+ (e9a6e42)

ci:
- fix ldd bin/../lib rpath match in linux packaging (6207c6e)
- use llvm-config shared libs and ucrt64 path on windows (333829b)
- add llvm 19+ debuginfo compat shim for windows build (2998546)
- allow reusing cross artifacts and capture windows gdb backtrace (80c696b)
- dump llvm module on windows verify crash (b7404cc)
- clean up release workflow and skip already-published tags (b6e618e)

## v0.8.1

Prebuilt standalone Jolt toolchains are now published on GitHub Releases for Linux (`x86_64`, `arm64`), macOS (`arm64`), and Windows (`x86_64`) with LLVM bundled directly inside each archive, so users can install and run `jolt` with zero separate LLVM installation. The self-hosted compiler now builds cleanly across Linux, macOS, and native Win32 (using `GetModuleFileNameA`, `CreateThread`, `_read`/`_write`, and Windows path/linker resolution) and locates its bundled `libjolt_core` and `lib/std/` automatically when invoked via `PATH`. One-line installers (`scripts/install.sh` for Linux/macOS and `scripts/install.ps1` for Windows PowerShell) download, verify SHA-256 checksums, extract into `~/.jolt`, and configure `PATH` automatically.

feat:
- bundle llvm for multi-os releases and add installers (2f09524)

## v0.8.0

Jolt now ships full native multi-platform support across Linux (`x86_64`, `aarch64`), Windows (`x86_64`, `aarch64`, pure Win32 with zero POSIX or `winpthreads` dependency), macOS (`arm64`, `x86_64`), iOS (`arm64` and Simulator), and Android (`arm64`, `x64`), with OS-family backends in `lib/core/sys/` and `lib/std/sys/` and a multi-OS GitHub Actions CI matrix verified on real Linux, macOS, and Windows runners plus Android NDK, QEMU ARM64, and Xcode iOS Simulator. Programs and C-ABI libraries can now be emitted as executables, shared libraries (`--emit shared`), or static archives (`--emit static`) with automatic cross-linker detection, Darwin-aligned archives, and Apple Silicon ARM64 C variadic ABI support. This release also adds shorthand URL and local-path syntax to `jolt add` and prunes dead compiler bindings.

feat:
- support shorthand URL and path specs in jolt add (2b9d38f)
- add android, ios, shared/static emit, and cross-linker (89a205f)
- reorganize sys backends with native win32, android, and darwin (abd953f)
- add native win32, android, and darwin sys backends (0b265aa)

fix:
- strip -unknown- vendor when finding android ndk clang (70404ee)
- use ucrt-compatible setjmp on windows and macos-latest runner (3098f41)
- emit darwin-aligned static archives for macos and ios (11c0b70)
- emit c variadic calls for darwin arm64 and macos version triple (d26715a)
- pass isVarArg=false in declareExportedExtern (5d0618b)
- submit darwin kevent read and write filters separately (86b3467)

refactor:
- prune dead LLVM bindings and deduplicate helpers (8d7ea9e)

test:
- add multi-os smoke tests and github actions ci (d1c9611)

ci:
- use actions/checkout@v7 for sha256 repo and share seed cache (fd8f532)
- link rust seed with its own runtime for stage-1 bootstrap (d39eacd)

## v0.7.6

Objects with `[Symbol.dispose]()` can now be captured and moved cleanly across
`spawn` tasks, `async` functions, and kept closures — running their cleanup
exactly once on normal completion, early cancellation, or closure drop with zero
double-dispose and zero leaks. The package manager adds `jolt remove <name>`,
deterministic sorted `jolt.lock` output, and `jolt install --frozen` lockfile
verification; `jolt lsp` adds `workspace/symbol` search and the VS Code
extension wires references, rename, quick-fix code actions, document/workspace
symbols, and `jolt.stdDir`. A GitHub Actions release workflow
(`.github/workflows/release.yml`) and POSIX one-line installer
(`scripts/install.sh`) package and install prebuilt toolchains with checksum
verification.

feat:
- support Symbol.dispose across tasks and closures (e411d84)
- add jolt remove and frozen lockfile install (e5cda0f)
- add workspace/symbol and wire full VS Code providers (2538f7e)

ci:
- add release artifact workflow and install.sh (f8b27d5)

## v0.7.5

The work-stealing task scheduler in `lib/core/taskCore.jt` now uses lock-free
Chase-Lev deques (two cache lines per worker to avoid false sharing between
thief `top` and owner `bottom`, zero-CAS owner push/pop, single-CAS FIFO
stealing, 4,096-slot local rings with global overflow spill, and atomic
`RUN_QUEUED -> RUN_ENDED` cancellation that avoids O(N) ready-queue scans on
completed tasks). The async I/O reactor in `lib/core/taskIo.jt` is upgraded
from O(N) `poll()` to O(1) `epoll` on Linux (handling both packed 12-byte
x86_64 and aligned 16-byte aarch64 `epoll_event` layouts) and `kqueue` on
macOS, with automatic `poll()` fallback on other targets. Verified at ~918k
tasks/sec on 8,000-task fanout, 48 concurrent TCP clients in 10 ms, 0.00 ms
idle user CPU, and 12/12 passing test suites under `JOLT_CHECK_MEMORY=1`.

perf:
- replace spinlock deques with lock-free Chase-Lev work stealing (bb6c7e9)
- upgrade async I/O reactor from poll to epoll and kqueue (8c4b72a)

## v0.7.4

The compiler now loads `lib/std/` lazily from the sysroot on disk
(`JOLT_STD_DIR`, `<exe>/../lib/std`, or `lib/std`) instead of embedding all 44
standard library modules as string literals inside `compiler/syntax/stdSources.jt`
(shrinking it from 220 KB to 15 KB so edits to `lib/std/` take effect immediately).
Builds now use a SHA-256 content-hashed incremental object cache (`.jolt/cache` or
`JOLT_CACHE_DIR`, disabled with `--no-cache` or `JOLT_NO_CACHE=1`), turning
unchanged rebuilds of the full self-hosted compiler from minutes into ~1.5 seconds.
Large programs also split LLVM optimization and machine code generation across
parallel Codegen Units (`--jobs <n>` / `-j <n>`, automatic on multi-core hosts)
while preserving deterministic linking and passing all 12/12 test suites.

feat:
- load lib/std/ lazily from sysroot on disk (b28321b)

perf:
- add content-hashed object cache and parallel LLVM CGUs (faca125)

## v0.7.3

Jolt now supports cross-compilation via `jolt build --target <triple>` (with
short aliases `linux-x64`, `linux-arm64`, `macos-arm64`, `macos-x64`,
`windows-x64`, and `windows-arm64`), emitting valid ELF ARM64, Mach-O
ARM64/x86_64, and COFF x86_64 object and bitcode files from a single compiler
binary. All OS- and architecture-specific constants, struct layouts (`stat`,
`dirent`, `sockaddr`, `addrinfo`, pthread sync buffers, `jmp_buf`), errno
lookup, CSPRNG backends, and `argc`/`argv` handling are isolated in
`lib/core/sys/` and `lib/std/sys/` with compile-time dead-branch folding so
foreign OS symbols are never emitted even in debug builds. Programs can now
query the compiled platform with `os()`, `arch()`, and `target()` from `std/os`.

feat:
- add --target cross-compilation and target branch folding (0a2311b)
- isolate OS/arch layers and add std/os platform queries (246f52f)

## v0.7.2

Release builds now link `libjolt_core.bc` through LLVM bitcode LTO so unused
core runtime code is stripped and hot helpers inline directly into user loops,
shrinking full-runtime release binaries from ~118 KB down to 16 KB (matching C
peak RSS across workloads). Typed JSON serialization and parsing now run
zero-copy with schema-order key matching and zero-allocation formatting,
template strings build in stack-allocated inline buffers, and the task
scheduler adds per-worker work-stealing deques with a bounded task-frame
freelist and zero idle CPU. Together these changes cut `json(10k)` by 2.9x,
cut `strings(200k)` by 1.7x, and dispatch 4,000 spawned tasks in under 4 ms
while passing all 612 conformance tests under `JOLT_CHECK_MEMORY=1`.

perf:
- zero-copy JSON reader, direct formatting, and schema-order key matching (591df8a)
- pool inline text buffers, use memmem, and div-100 itoa (d320a4f)
- link core bitcode for release LTO and stack-allocate text builders (a1a9c03)
- add work-stealing task deques and bounded task-frame freelist (f742673)

fix:
- isolate pthread locks from copied task scheduler and I/O structs (960ff8a)

## v0.7.1

The repository now separates the compiler (`compiler/`), the minimal language
core (`lib/core/`, shrinking `libjolt_core.a` from 563 KB to 287 KB), and a
self-contained multi-file standard library (`lib/std/`). All standard library
implementations (`math/`, `crypto/`, `regex/`, `json/`, `fs/`, `io/`, `net/`
including TLS, `process/`, `os`, `random`, `time/`, and `collections/`) now
live directly in `lib/std/` with zero duplicate runtime shims, and `std/math`
exports a full set of mathematical constants, trigonometry, floating-point,
and integer helpers. Lazy on-demand `std/` loading in the compiler cuts full
conformance suite run time more than in half (36s vs 76s) while maintaining a
byte-for-byte identical self-hosted fixed point.

refactor:
- host full stdlib in lib/std/, shrink lib/core/, add lazy loading (c3bc705)

## v0.7.0

Jolt is now fully self-hosted: the entire compiler (`src/`), native C-ABI
runtime (`runtime/`, 280 exported symbols), formatter (`jolt fmt`), language
server (`jolt lsp`), package manager, and CLI are written in pure Jolt (`.jt`)
with zero Rust dependency. Both the runtime and the compiler compile themselves
to a byte-for-byte identical Stage 2 == Stage 3 fixed point via LLVM 18, and
the full test suite passes under `JOLT_CHECK_MEMORY=1` (611/611 conformance
programs, 144 documentation samples, freestanding builds, showcase apps,
HTTPS/TLS, C ABI, DWARF debug info, package permissions, formatting, and LSP).
The Rust bootstrap workspace has been retired in favor of the self-hosted
`Makefile` and `scripts/test.py` toolchain.

feat:
- add C-ABI exports, Pointer helpers, Atomic globals, and obj/link flags (607604f)
- port entire runtime to pure Jolt (d3ac125)
- port syntax frontend and formatter to pure Jolt (9e79986)
- port semantic analyzer and LSP to Jolt (aa819cc)
- port codegen, cli, and driver to Jolt (070e798)

refactor:
- retire Rust bootstrap and switch to self-hosted build (a30d4b4)

docs:
- cut releases only for milestones, major features, or fix batches (29d2cd1)

## v0.6.27

Three end-to-end showcase applications now live in `examples/` and run under
`JOLT_CHECK_MEMORY=1` in the test suite: an authenticated concurrent JSON REST
API server (`api_server.jt`), a recursive regex file search CLI (`jgrep.jt`),
and a multi-core priority job scheduler with arena scratch buffers
(`job_scheduler.jt`). Explicit `.clone()` calls on `Shared<T>`, `Weak<T>`,
`Channel<T>`, and `Pointer<T>` handles now also compile cleanly through
codegen instead of panicking.

feat:
- add REST API, jgrep, and job scheduler showcase apps (8b3a018)

fix:
- allow .clone() on Shared, Weak, Channel, and Pointer (5d43f69)

## v0.6.26

Jolt now includes a package manager (`jolt init`, `jolt add`, `jolt install`,
and `jolt.lock`), compile-time capability permissions for dependencies, and
expanded IDE refactoring support in `jolt lsp`. Projects can depend on local
path packages or pinned git repositories, enforce per-package `allow`
capabilities (`fs`, `net`, `os`, `io`, `unsafe`) with transitive attenuation,
and use find-references, cross-file rename, document outline symbols, and
compiler-powered quick-fix code actions in editors.

feat:
- add package manager, capability permissions, and LSP refactorings (dc10e51)

## v0.6.25

Compiler ergonomics and `std/http` TLS support are now in place. Programs can
pass functions and closures directly to unawaited `async` tasks (automatically
heap-allocating captured environments), call inline arrow expressions,
ternaries, and nullish-coalesced functions directly, use `instanceof` with
narrowing on nullable classes and unions, and make `https://` requests with
`fetch` using on-demand OpenSSL loading (`libssl`) with SNI and certificate
verification.

feat:
- enable callable exprs, async fn args, nullable instanceof, and HTTPS (0234a10)

## v0.6.24

The standard library now includes five new modules: `std/io`, `std/http`,
`std/crypto`, `std/regex`, and `std/collections`. Programs can read stdin and
convert between UTF-8 strings and `Bytes` via `TextEncoder`/`TextDecoder`,
build async HTTP/1.1 servers and clients with `serve` and `fetch`, compute
SHA-256/HMAC-SHA256 digests, OS CSPRNG random bytes, and hex/base64 encodings,
run linear-time regular expressions with capture groups and replacements, and
use generic `Deque<T>`, `PriorityQueue<T>`, and generational `Pool<T>` data
structures.

feat:
- add std/io, std/http, std/crypto, std/regex, and std/collections (3f29876)

## v0.6.23

Networking in `std/net` is now fully non-blocking and async, backed by a
`poll`-based I/O reactor integrated with the task scheduler, and `std/time`
now exports `AbortController` and `AbortSignal` for cooperative cancellation.
Programs can handle concurrent TCP connections without blocking worker threads,
cancel pending socket operations cleanly with `timeout` or `Promise.race`, and
propagate abort signals and reasons across spawned tasks via `signal.aborted`
and `await signal.untilAborted()`.

feat:
- add async std/net reactor and AbortController (962a0b8)

test:
- update TCP tests for async std/net (3c063f2)

## v0.6.22

Low-level and systems programming support in `std/mem` and `@extern("C")` is now
complete. Programs can use `Arena` (`new Arena(bytes)` with automatic cleanup,
or `Arena.fromBuffer(ptr, bytes)` in freestanding `"runtime": "none"` builds)
and `unsafe alloc<T>` / `realloc` / `free` for manual memory management, emit
inline assembly inside `unsafe` using `asm` with named `{name}` operands and
clobbers, and pass or return plain C-compatible structs directly by value across
`@extern("C")` boundaries.

feat:
- add Arena, raw alloc/free, inline asm, and C struct ABI (1ede953)

## v0.6.21

Jolt now matches or beats C (`clang -O2`) and Rust (`rustc -O`) across CPU,
memory-bandwidth, struct-array, string, and multi-threaded workloads while
keeping TypeScript syntax and memory safety. Short strings up to 23 bytes are
now stored inline with Small String Optimization (zero heap allocation or
reference counting), borrowed strings skip retain/release across reads and
comparisons, string equality compiles to inline `memcmp`, array headers and
elements carry LLVM TBAA metadata, and `--release` builds emit unchecked
integer arithmetic while debug/run/test builds remain overflow-checked.
Programs can also allocate pre-sized arrays in one step using
`new Array(n).fill(value)` (with hardware `memset` fast paths) and
`Array.from({ length: n }, (_, i) => ...)` / `Array.from(source, fn)`.

perf:
- add SSO, pre-sized arrays, TBAA, and release overflow (224ec84)

## v0.6.20

Codegen and runtime hot paths have been optimized across arrays, strings,
numbers, JSON, and release builds. Array length/element access and unique-owner
`push` are now inlined directly in LLVM IR with `nocapture`/`cold`/`llvm.expect`
hints, `realloc` growth, and `-O3` release passes; template strings reuse
thread-local buffers with zero-allocation number formatting; unique-owner
string/array releases and unchecked runs skip unnecessary atomic RMWs; and
`std/json` uses zero-copy borrowed keys and unescaped string fast paths.

perf:
- inline array hot paths, pool text builders, and optimize JSON (d7c95b4)

## v0.6.19

Debug builds now emit DWARF debug information covering compile units, source
files (entry `.jt`, imported local modules, and `std/*`), functions, statement
and expression line/column mappings, and primitive/pointer parameters and local
variables. Debuggers such as `gdb` and `lldb` and tools such as `addr2line` and
`llvm-dwarfdump` can now set breakpoints, unwind stack frames, and inspect
locals on executables produced by `jolt build`, while `jolt build --release`
keeps stripping debug sections for lean release binaries.

feat:
- emit DWARF debug info for source files, functions, and lines (f289c02)

## v0.6.18

The standard library now includes `std/path`, `std/process`, binary `Bytes`
I/O, and directory operations. Programs can manipulate and normalize paths with
`std/path` (`join`, `dirname`, `basename`, `ext`, `isAbsolute`, `normalize`),
spawn child processes and inspect `cwd()` / `pid()` with `std/process` (`run`,
`Command`, `Output`, `ProcessError`), read/write binary `Bytes` and manage
directories in `std/fs` (`readBytes`, `writeBytes`, `readDir`, `createDir`,
`removeFile`, `removeDir`, `isFile`, `isDir`), and send/receive binary `Bytes`
over TCP via `TcpStream.readBytes` / `writeBytes` in `std/net`.

feat:
- add std/path, std/process, and binary fs/net operations (84e08c3)

## v0.6.17

A Language Server (`jolt lsp`, crate `compiler/jolt_lsp`) and a zero-dependency
VS Code extension client (`editors/vscode/extension.js`) are now built. Opening
`.jt` files in VS Code provides live syntax, type, ownership, and freestanding
diagnostics, hover types and function signatures, go-to-definition across local
modules, document formatting (`jolt fmt`), and completions (`std/*` imports,
object/class members, locals, and keywords). `jolt_lsp` depends only on
`jolt_syntax`, `jolt_sema`, and `jolt_fmt` with zero LLVM dependency.

feat:
- add jolt lsp server and VS Code extension client (a28f6f8)

## v0.6.16

Jolt source files now use the `.jt` extension (and `.test.jt` for test files)
instead of `.jolt`. Module resolution, `jolt test`, `jolt fmt`, the VS Code
extension, the standard library under `std/`, all showcase examples, and the
entire conformance test suite have been updated to `.jt`.

feat:
- switch source file extension from .jolt to .jt (b632387)

## v0.6.15

`std/math` and `std/mem` now contain freestanding-safe pure-Jolt helpers
alongside documented summaries of their compiler intrinsics. `std/math` exports
`lerp`, `degToRad`, `radToDeg`, `gcd`, `lcm`, `isPowerOfTwo`, and
`nextPowerOfTwo`; `std/mem` exports `isAligned`, `alignDown`, and `alignUp`.
All helpers work in both default and `"runtime": "none"` freestanding builds.

feat:
- add pure-Jolt helpers to std/math and std/mem (4d0a5d2)

## v0.6.14

The repository is now organized as a modular language workspace with clean
top-level pillars: `compiler/` (`jolt_syntax`, `jolt_fmt`, `jolt_sema`,
`jolt_codegen`, and `jolt_cli`), `runtime/`, `std/` (with `std/core/` for the
auto-loaded prelude), compiler-agnostic `tests/`, `examples/`, `editors/`, and
`docs/`. Only `jolt_codegen` depends on LLVM 18, keeping frontend, formatter,
and semantic crates fast to rebuild and ready for a future LSP. Five new
runnable showcase programs (`hello`, `json_config`, `tcp_echo`,
`isolate_workers`, and `low_level_packet`) were added to `examples/`, and
`README.md` was updated to match the shipped language.

refactor:
- split compiler crates, move std/, add examples (25b1377)

## v0.6.13

TCP networking is now available in `std/net` with `TcpListener`, `TcpStream`,
and `NetError`. Programs can bind listeners (`TcpListener.bind`), accept
connections, connect clients (`TcpStream.connect`), read and write text with
configurable read/write timeouts, inspect local and peer addresses, and rely on
deterministic `[Symbol.dispose]()` cleanup to close sockets automatically.
Spawning tasks via `spawn(...)` now starts worker threads immediately so
background servers run concurrently before the first `await`.

feat:
- add std/net TcpListener and TcpStream (26f43f8)

## v0.6.12

Wall-clock and monotonic clocks (`nowMs`, `monotonicMs`) are now available
in `std/time`, alongside the new `std/json` module for JSON parsing and
serialization. Programs can decode typed values with `parse<T>(raw)` (returning
`Result<T, JsonError>`), encode values with `stringify(value)`, and work with
dynamic JSON trees via `parseValue(raw)` and `JsonValue`, including nested
objects, arrays, fixed-size arrays, tuples, optional fields, string sets, and
recursive types. Moving or returning a narrowed boxed optional now releases its
heap box cleanly with zero leaks.

feat:
- add std/time clocks and std/json (a39c313)

## v0.6.11

Crash containment with `isolate` and `CrashError` is now built. Calling
`isolate(() => ...)` on a synchronous function returns `Result<T, CrashError>`
directly, while calling `isolate(async () => ...)` returns
`Promise<Result<T, CrashError>>`, catching runtime bugs and `panic(...)` calls
(including across nested `await` points) instead of aborting the process.
Mutating borrowed outer variables inside `isolate` is rejected at compile time,
and any `Shared` value being updated during a crash is poisoned so half-finished
updates are never read.

feat:
- add isolate crash containment and CrashError (0613106)

## v0.6.10

Functions (`(x: T) => U`), `Promise<T>`, and objects with `[Symbol.dispose]()`
cleanups can now be stored in fields and containers. Programs can keep plain
function values and stateful closures in object fields, class fields, and
arrays and call them directly (`btn.onClick(5)`, `handlers[0](4)`), keep
`Promise<T>` handles in fields and `Promise<T>[]` queues with `pop`/`shift`,
and place cleanup objects inside arrays, tasks, `spawn`, `Channel<T>`, and
`Shared<T>` with deterministic disposal and zero leaks.

feat:
- allow functions, promises and cleanups in containers (4b86bf5)

## v0.6.9

Compile-time evaluation for module-level `const` objects, tuples, and fixed-size
arrays (`Array<T, N>`) is now built. Lookup tables and configuration records
computed with `Array.fill`, loops, `switch`, bitwise operations, and
`wrap`/`clamp`/`safe` arithmetic are evaluated at compile time and emitted into
read-only `.rodata` globals in both regular and `"runtime": "none"` builds,
while mutating a module-level constant directly, via a `mut` view, or through a
mutating function call is rejected at compile time.

feat:
- evaluate const objects and fixed arrays (9e40859)

## v0.6.8

The `Copy` built-in generic constraint (`T extends Copy`), default type
parameters (`<T = number>`, `<A, B = A>`), generic class methods, generic arrow
functions (`<T>(x: T) => ...`), and generic interfaces with methods
(`interface Mapper<In, Out>`) are now built. Generic code can copy `Copy`
values without moving or cloning, omit trailing defaulted type arguments, and
use generic interfaces both statically and as dynamically boxed values.

feat:
- add Copy, defaults, generic methods and interfaces (4c46859)

## v0.6.7

Volatile pointer operations (`volatile.read`, `volatile.write`) and inline
lock-free atomics (`Atomic<T>`) are now built in `"std/mem"`. Programs can
read and write memory-mapped registers inside `unsafe` without compiler
reordering, and use safe zero-allocation `Atomic<T>` values across concurrent
tasks and `"runtime": "none"` freestanding builds with `load`, `store`,
`exchange`, `compareExchange`, `add`, `sub`, `and`, `or`, and `xor`.

feat:
- add volatile and Atomic<T> in std/mem (f9c5ca1)

## v0.6.6

Freestanding builds with `"runtime": "none"` and `jolt.json` project
configuration are now built, completing the low-level milestone. Programs can
declare `"entry"` and `"runtime": "none"` in `jolt.json` (or pass `--runtime none`
to `jolt build`, `jolt run`, and `jolt check`), compile and link native
executables with zero `libjolt_runtime.a` symbols using fixed-size arrays,
layout attributes, `std/math`, `std/mem`, `unsafe`, `@extern("C")`, `Result`,
and generics, while receiving compile-time `runtime-required` diagnostics for
heap or scheduler features.

feat:
- add runtime none mode and jolt.json (fbfbc34)

## v0.6.5

Automatic heap boxing for recursive types and dynamic interface values is now
built without needing any `Box<T>` wrapper. Programs can write recursive
optional or array types like `type Tree = { value: number; left: Tree?; right: Tree? }`
and store heterogeneous classes behind interfaces in variables, fields, arrays
(`Shape[]`), optionals, and return values with deterministic cleanup, cloning,
field access, and dynamic method dispatch.

feat:
- auto-box recursive types and interfaces (3c9ecc0)

## v0.6.4

Fixed-size inline arrays (`Array<T, N>` and `Array.fill(value)`) are now built.
Programs can store fixed-length homogeneous arrays inline on the stack or
inside structs with zero heap allocation, index them with runtime bounds
checking, pass them directly as `View<T>`, take mutable views or raw pointers,
iterate with `for...of`, and measure their exact byte size with `sizeOf`.

feat:
- add fixed-size Array<T, N> and Array.fill (9d5cb79)

## v0.6.3

Layout attributes (`@layout("C")`, `@packed`, `@align(N)`) and compile-time
`sizeOf<T>()` / `alignOf<T>()` from `"std/mem"` are now built. Programs can
pin struct layouts for C interop, binary protocols, and cache-line alignment,
query exact byte sizes and alignments in constants and generics, and rely on
nominal typing and safe unaligned access for packed fields.

feat:
- add layout attributes, sizeOf, alignOf (6a8b3c4)

## v0.6.2

`unsafe` blocks and expressions, `@extern("C") declare function`, and
`import { Pointer } from "std/mem"` are now built. Programs can call external C
functions directly using the C ABI, create raw pointers safely with
`array.pointer()`, `view.pointer()`, and `Pointer.of(x)`, and read, write,
index (`p[i]`, `p[i] = v`), offset (`p.add(n)` / `p.offset(n)`), and cast
(`p.cast<U>()`) pointers inside `unsafe`, with `Pointer<T>?` matching C's
nullable pointer layout.

feat:
- add unsafe, extern C, and Pointer (07542d7)

## v0.6.1

Replaced integer overflow methods with `import { wrap, clamp, safe } from "std/math"`
(`wrap.add/sub/mul`, `clamp.add/sub`, `safe.add/sub/mul`). Integer primitives stay
free of extra methods and global scope stays clean, while low-level code can import
wrapping, clamping, and nullable checked arithmetic directly from `std/math`.

feat:
- add std/math wrap, clamp, safe (6ef53fd)

test:
- migrate overflow tests to std/math (8998cdf)

## v0.6.0

Milestone 6 (low-level programming) begins with explicit integer overflow
methods (`wrappingAdd`, `wrappingSub`, `wrappingMul`, `saturatingAdd`,
`saturatingSub`, `checkedAdd`, `checkedSub`, `checkedMul`), the `Bytes`
type alias for `u8[]`, and checked position-based array windows (`array.view`,
`mut array.view`, and `view.view`). Sized integers can now perform wrapping
hash/checksum arithmetic, saturating math, and optional checked math without
trapping on overflow, and byte buffers can be windowed with bounds checks and
mutated in place.

feat:
- add overflow methods, Bytes, view (714c533)

## v0.5.21

Module export lists (`export { a, b as c }`), re-exports
(`export { a as b } from "./mod"`), and namespace imports
(`import * as ns from "./mod"`, `import * as os from "std/os"`) are now built.
Modules can re-export values, constants, classes, enums, and types through
barrel files, and callers can access module exports through a namespace prefix
including qualified types (`ns.Point`), constructors (`new ns.Counter()`),
static methods (`ns.Counter.zero()`), enums (`ns.Color.Blue`), constants, and
callbacks. Module-level constants are now checked and evaluated in module
dependency order.

feat:
- export lists and namespace imports (ecb836e)

## v0.5.20

Function parameter destructuring (`function show({ name, age }: User)`,
`([a, b]: [number, number]) => a + b`) is now built. Functions, methods,
constructors, and closures can unpack object, array, and tuple parameters with
renaming, nested patterns, lazy defaults, holes, `...rest`, and parameter
defaults, borrowing fields when read and inferring ownership when rest patterns
take objects.

feat:
- add parameter destructuring (ca0ebf3)

## v0.5.19

Optional calls (`fn?.(x)`, `obj?.method(x)`), optional indexing (`arr?.[0]`,
`pair?.[1]`), and chained optional calls and indexing (`user?.tags[0]`,
`list?.[0].greet("hi")`) are now built, along with optional function types
`((...) => R)?` and optional `.length`/`.byteLength`/getter reads. Indexes and
arguments are evaluated lazily only when the receiver is non-null, and mutating
methods like `arr?.push(x)` update the receiver in place when present.

feat:
- add optional calls and indexing (8a3739b)

## v0.5.18

Rest parameters (`...nums: number[]`) and spread call arguments (`f(...arr)`,
`f(...tuple)`, `arr.push(...other)`, `arr.unshift(...other)`) are now built.
Functions, methods, constructors, closures, and generics can accept variable
numbers of trailing arguments as an owned array, and callers can unpack tuples
into fixed parameters or spread arrays, views, and tuples into rest parameters
and `push`/`unshift` with full ownership tracking.

feat:
- add rest parameters and spread arguments (0a613fd)

## v0.5.17

Tuple types (`[A, B]`) and mixed-type `Promise.all` are now built. Programs can
declare and construct inline fixed-size tuples, read and assign elements by
literal index (`pair[0]`, `pair[1] = v`), inspect `pair.length`, destructure
tuples with defaults and `...rest`, use tuples as `Map` keys, and await
heterogeneous tasks with `const [user, count] = await Promise.all([...])`.

feat:
- implement tuples and mixed-type Promise.all (ac26373)

test:
- check Promise.race for mixed promise types (272872a)

## v0.5.16

Object and array destructuring are now built for `const`, `let`, and `for...of`
loops. Programs can unpack fields and elements with renaming, nested patterns,
lazy defaults on `null` or short arrays, and `...rest` patterns, borrowing
destructured fields from variables while giving owned names from call results,
`let`, and rest patterns.

feat:
- implement object and array destructuring (160844d)

## v0.5.15

`array.drain()` and optional `place.take()` are now built. Programs can drain
an array field or variable into a new owned array leaving it empty, and take
the value out of an optional field, array element, or `let` variable leaving
`null` (including classes with `[Symbol.dispose]`), without consuming the
owning object.

feat:
- implement array.drain() and place.take() (08dd181)

## v0.5.14

Object spread (`{ ...a, x: 1 }`) is now built. Programs can build new objects
from existing ones, merge defaults with optional patch objects without `null`
overwriting set fields, and keep originals usable whenever only copied fields
are taken while moving objects whose non-copied fields are transferred.

feat:
- implement object spread (55003e6)

## v0.5.13

Comment noise across the compiler and runtime is trimmed to match the
repository's comment rules: duplicate `// doc #rule` pointers within a
file and trivial internal `///` restatements on private helpers and
fields are removed, while all `pub` API docs, `# Safety` and `// SAFETY:`
blocks, and non-obvious why/invariant comments stay.

chore:
- trim redundant internal and duplicate rule comments (69a0289)

## v0.5.12

The test suite is parallelized and debloated: `tests/conformance.rs` runs
across CPU cores, `tests/messages.rs` is trimmed from 266 duplicate
snapshots down to 39 core format and multi-span checks, and 1,300
fragmented single-case programs under `tests/programs/` are consolidated
into 178 topic files with every assertion preserved. LLVM native target
initialization is guarded with `OnceLock` so parallel builds stay
thread-safe.

fix:
- guard LLVM native target init with OnceLock (028bbf0)

test:
- parallelize conformance runner and debloat test suite (f018c8f)

## v0.5.11

Declaring a variable from another whole variable (`const b = a` or
`let b = a`) now always moves an object, an array or any other owned
value, instead of having `const` borrow in some functions and move in
others depending on lines further down. Copied types (`number`, `string`,
`boolean`, handles) still copy, `.clone()` makes an explicit copy, and a
`const` for a field, an element, a view or a borrowed call result still
borrows.

feat:
- move when const names a whole variable (792b85f)

test:
- update tests for const whole-variable moves (4807274)

docs:
- move when const names a variable (18a0146)

## v0.5.10

Step 5, concurrency, is finished here. Tasks run on every core, are waited
for alone or several at once, pass values through channels, share objects
through `Shared`, are kept in a `TaskGroup`, and end with their owner,
cleanups and all; rules A and B are checked by the compiler. The roadmap
lists what the step leaves and which step builds it: functions and
promises in fields, with `Box` and interfaces as values, in step 6. The
next release is the first of step 6.

docs:
- where step 5 ends (208ea7d)
- close step 5, list what it leaves (b3d7f7f)

## v0.5.9

`TaskGroup` is built: a server can keep one task per connection with no
fixed list of them. `tasks.add(handle(conn))` starts a task the group
owns, a task that is done is freed at once, `await tasks.join()` waits for
the rest, and leaving the code that owns the group ends every task still
in it, with its cleanups.

feat:
- keep a changing set of tasks with TaskGroup (38143cc)

test:
- cover TaskGroup (9d4b590)

docs:
- say what a TaskGroup is and who owns it (7e6bd98)
- TaskGroup is built (a031b3b)

## v0.5.8

Tasks run on every core: the thread the program started on and one thread
for each other core take tasks from one line, so tasks that do not wait
for each other run at the same time. Letting go of a task that runs on
another core waits until it stops, a `Shared` lock held by another task is
waited for, and a `console` line is never mixed with another. Five tests
that expected the order one thread gave are changed to check only what is
still promised.

feat:
- run tasks on every core (1acd31a)

test:
- stop relying on one thread's order (94b2df6)

docs:
- tasks run on every core (ee9ce8b)
- tasks run on every core (0282a5b)

## v0.5.7

`Shared<T>` and `Weak<T>` are built: tasks that must see and change the
same data share one object, reached with `read` and `update` while its
lock is held. Nothing borrowed leaves the lock, `read` changes nothing,
and a lock taken again from inside its own function stops the program with
`shared-in-use`. A `Weak<T>` from `weak()` is a back link that does not
keep the object alive. A method called on a value that already has an
error no longer adds a second error for the function it is passed.

feat:
- share one object between tasks with Shared<T> and Weak<T> (00f2d56)

fix:
- report one error for a method called on a value that has one (ada92fe)

test:
- cover read, update, weak handles and the lock (3323dfd)

docs:
- say what a shared object costs and how its lock is held (ca40d42)
- Shared and Weak are built (2cda428)

## v0.5.6

`Channel<T>` is built: tasks pass values to each other through a bounded
queue, with `send`, `receive`, `close` and `for await`. Sending moves the
value, a full channel makes the sender wait, and many tasks can share one
channel, since its handles copy like strings. A `receive` that loses a
race or times out takes no value, so nothing that was sent is ever lost.

feat:
- pass values between tasks with Channel<T> (8153a23)

test:
- cover sending, receiving, closing and for await (e21cb2e)

docs:
- say what a channel costs and what closing and letting go do (5a1694e)
- Channel is built (a43870e)

## v0.5.5

A number of tasks that is known only when the program runs can be waited
for: `Promise.all`, `Promise.allSettled` and `Promise.race` take an array
of promises that a variable holds or that the `map` of an array gives, as
in `await Promise.all(paths.map((path) => measure(path)))`. Awaited there,
the tasks borrow their element and what the call passes from the code
around, and `changed-by-tasks` keeps them from changing what they share.
An array of promises is grown with `push` and handed on whole, so no
promise is ever held twice.

feat:
- wait for an array of promises, and for the tasks map starts (897b30c)

test:
- cover arrays of promises and tasks started by map (71196bc)

docs:
- say what an array of promises is for, and how map lends (4e3623c)
- arrays of promises and map with Promise.all are built (0b24adb)

## v0.5.4

`Promise.all`, `Promise.allSettled`, `Promise.race` and `timeout` run:
several tasks, written in the call, are waited for at once, and the ones
still going when the answer is there are ended. Awaited where they are
written, such tasks borrow what they are passed, and the new compile error
`changed-by-tasks` keeps two of them from changing what the other uses. A
debug build of a program with an `async` function that nothing calls no
longer fails.

feat:
- wait for several tasks with Promise.all, allSettled, race and timeout (255d2aa)

fix:
- build a program with an async function that nothing calls (5134c08)

test:
- cover waiting for several tasks and rule B (80ec8ab)

docs:
- say how several tasks are waited for at once (07eb5d5)
- Promise.all, race and timeout run, rule B is checked (b90338d)

## v0.5.3

A fix. A program could put promises in an array and read one out again, as
in `await tasks[0]`, which left the promise in the array and freed its
task twice when the program ran. An array of promises, and a type
parameter that stands for a promise, are now refused as `not-built-yet`,
until arrays of promises are built with `Promise.all`.

fix:
- refuse an array of promises until one is built (176534a)

docs:
- an array of promises is not built yet (a8f7d0d)

## v0.5.2

`spawn` runs: any function, `async` or not, is started as a task of its
own, and the task of an `async` closure runs whether it is waited for
where it is called or later. A task that no `await` waits for where it
starts takes along the variables its function uses, and gives back what
the function returns of them. The release also closes a hole from 0.4: a
function that used a view could be kept, or go with a task, past the array
the view was a part of, and is now the compile error
`moved-out-of-borrow`.

feat:
- run the tasks that spawn starts and those of async closures (efb37c9)

fix:
- refuse a view in a function that outlasts its array (3504e5e)

test:
- cover spawn, async closures and views in kept functions (2277f6f)

docs:
- say how spawn starts a task and what it takes along (92c6755)
- spawn and async closures run (f711dcc)

## v0.5.1

A fix for tasks that are waited for where they start. What such a call is
passed stays lent until its task is done, and no longer only until the
call returns: an array passed where the parameter also takes `null` is
safe to grow after a wait, where 0.5.0 left the caller with freed memory,
and an object with no name made for the call is cleaned up when the task
is done, where 0.5.0 cleaned it up at the end of the scope.

fix:
- end the loan of an awaited call at the await (4c688d1)

test:
- cover the loan of an awaited call (01c18bb)

docs:
- an awaited call lends until its task is done (433458f)

## v0.5.0

Step 5, concurrency, starts here: a program with `async` functions is
built and run. A call starts a task and runs it up to its first wait,
`await` waits for it, a promise is named, passed and returned, and a
promise that is let go of ends its task, which runs its cleanups. A task
is one block of memory with no stack of its own, and `sleep` from
`std/time` is the first thing one waits for. Tasks run on one thread for
now; `spawn`, the functions of `Promise`, `Channel` and `Shared` are still
checked and not built.

feat:
- run the tasks of async functions (3b8febe)

test:
- cover running tasks (5b0c5a3)

docs:
- say how a task runs and what it costs (476da5b)
- step 5 starts, tasks of async functions run (818a5d6)

## v0.4.42

Step 4, the library, is finished here. Arrays, views, `Map`, `Set`,
strings, `std/fs`, `std/os`, `std/random`, `std/test` and `jolt test` are
built and are Jolt's own, and a program is made of files that import from
each other. The roadmap lists what the step leaves and which step builds
it: functions in fields with the task runtime, and `Box`, types that hold
themselves and interfaces as the type of a value with the heap types
written in Jolt. The next release is the first of step 5.

docs:
- where step 4 ends (113415d)
- close step 4, list what it leaves (1e40cdb)

## v0.4.41

A move no longer costs a hidden copy. A variable whose array or object had
moved on, into a field, a new object or a function that keeps it, went on
counting it until its scope ended, and the first `push` after the move
then copied the whole array because two places seemed to hold it. The
variable now holds nothing from the move on, so `const user = { name, tags
}; user.tags.push("new")` grows the array where it is. Programs print what
they printed before.

perf:
- empty a variable where its object moves on (4a52bbb)

docs:
- empty a variable where its object moves on (a4056fd)
- say what a move leaves in its variable (1ae7df7)

## v0.4.40

A type parameter can now extend one of the interfaces the language has of
its own. `T extends Comparable` lets a function or a class use `<` and `>`
on its values, `Equatable` lets it use `===`, `Clone` lets it call
`clone()`, and `Hashable` lets it use them as keys. Without the promise
those are errors in the generic code itself, and a call or a `new` that
gives the parameter a type without it is reported where it is written:
`new Map<() => void, number>()` is refused at that line, where it used to
fail inside the library.

feat:
- check type parameters against the built-in interfaces (1d4cb3e)

test:
- cover the built-in interfaces (5b755e9)

docs:
- say what a type parameter that extends a built-in interface may do (6c5d7d8)

## v0.4.39

A program can now be more than one file. `import { parsePort, Config }
from "./config"` takes what `config.jolt` exports: functions, classes,
types, interfaces, enums and constants, from the same folder, a folder
below or one above. `jolt build`, `run`, `check` and `test` follow the
imports of the file they are given, so a test file imports the code it
tests. An error in another file is shown with that file's path and line, a
file that is not there is `unknown-module`, and files that import each
other are `import-cycle`.

feat:
- import from the other files of a program (c3b652f)

test:
- cover imports between files (2e53e82)

docs:
- say which file an import names and where a program starts (876cd21)
- mark imports between files built (a6ac422)

## v0.4.38

`Map` and `Set` are gone through with `for...of`: one name for each value
of a `Set`, and `[key, value]` for each entry of a `Map`, where the two
names stand for what the `Map` keeps, so a value is changed in place and
no pair is built. `getOrInsert` makes grouping one line, as in
`groups.getOrInsert(key, []).push(item)`, and `NaN` is a key like any
other. A key that is changed where its collection keeps it used to be lost
in the hash table; that is now the compile error `key-changed`, and a
collection cannot be changed inside a loop through it.

feat:
- loop through Map and Set, add getOrInsert, guard keys (ec3e3d3)

test:
- cover loops, getOrInsert, NaN keys and the key rule (c7d5304)

docs:
- go through a Map and a Set, and keep keys as they are (a78f2b9)
- mark the rest of Map and Set built (a40c5c5)

## v0.4.37

Arrays gain three things. `...` in an array puts the elements of another
array or view in, as in `[0, ...numbers, 9]`, and `[...text]` has the
characters of a string. `concat` works on arrays of objects: like the
spread, it moves the objects and uses up the arrays they come from, so
nothing is copied unless `.clone()` asks for it. `sort` and `reverse` give
an array with no name on, so `names.clone().sort()` is a sorted copy; on
an array with a name, using what they give is a compile error that says
why and offers the fix.

feat:
- spread into an array, concat objects, give a sorted copy on (b0bf4a5)

test:
- cover spread, concat of objects and what sort gives (6a23573)

docs:
- spread into an array, and what sort and reverse give (c988686)
- mark spread, concat of objects and sorted copies built (0ac4566)

## v0.4.36

Arrays are now compared with `===`: two are equal when they have the same
length and equal elements, at any depth, so arrays of arrays and objects
that hold an array compare too. That makes `expect(list).toEqual([1, 2,
3])` work in a test, lets `includes` and `indexOf` find an array among
arrays, and lets an array be the key of a `Map` or a value of a `Set`.
`names === []` asks whether an array is empty, whatever it holds.

feat:
- compare arrays with === (b122f88)

test:
- cover arrays compared with === (fe799a3)

docs:
- compare arrays at any depth (7a9c9d5)
- mark comparing arrays built (6a0993a)

## v0.4.35

An array literal now takes the objects it is written with. `[user]` used
to give the array a copy of `user` that nobody asked for, and left the
name usable; now `user` moves into the array as it moves into a field, a
use of it afterwards is `used-after-move`, and `[user.clone()]` is how a
copy is asked for.

fix:
- move a named object into an array literal (f842197)

test:
- cover an array literal taking its elements (c39c2be)

docs:
- move a named object into the array it is written in (5ec8a41)

## v0.4.34

`Map` and `Set` now find a key through a hash table, so `has`, `get`,
`set` and `add` take the same short time on a hundred thousand entries as
on ten, where each used to compare the key with every entry. Nothing a
program sees changes: keys are compared as `===` compares them, entries
keep the order they were added in, and `keys()` and `values()` are still
views of them. The hash is one fixed function with no key chosen at start,
so nothing is kept where the program cannot see it.

perf:
- find a key through a hash table (3d0bd83)

test:
- cover many keys, keys of each kind and order after delete (842fb56)

docs:
- find a key of a Map and a Set through a hash table (5be0108)
- mark the hash table of Map and Set built (8ea62f6)

## v0.4.33

`expect(value)` in `std/test` now borrows the value and copies nothing:
the `Expectation<T>` it gives is the value where it is kept. A test can
check a large object without a clone, hold the `Expectation` in a `const`
for several checks, or pass it to a function, and the borrow checker
reports a value that is changed or moved while its `Expectation` is in
use. A function with type parameters can now take a `View<T>`, and a view
given where a type parameter stands alone is reported at the call.

feat:
- borrow the value in expect (1152831)

test:
- cover expect borrowing its value (07453f3)

docs:
- make expect borrow its value (fcaaad2)
- mark expect borrowing built (8769fc5)

## v0.4.32

`filter` now gives a lazy view and allocates nothing. The function runs on
each element as the view is gone through, so `orders.filter((o) =>
o.open)` works in `for...of` and in a chain with `forEach`, `map`, `find`,
`some`, `every` and `reduce`, on arrays of objects as well as of numbers
and strings. A lazy view has no `length` and no `[i]`; `count()` goes
through it and gives how many it picks, and `clone()` makes an array of
them. The borrow checker keeps the array from growing while the lazy view
is in use.

feat:
- give a lazy view from filter (451f43c)

test:
- cover the lazy view (6e04d27)

docs:
- make filter give a lazy view (4ec2c29)
- mark the lazy view built (d203267)
- count the words used once through a lazy view (3f7bf42)

## v0.4.31

`find`, `at` and `Map.get` now give the element where it is. For an array
or a `Map` of objects the result is a `T?` that borrows the object, so
`counts.get(word)!.times += 1` changes the entry in the `Map` and nothing
is copied; numbers and strings are values as before. `value?.clone()`
copies what is there when a copy is wanted. A function of a program's own
can return such a borrow too, with `null` on another path.

feat:
- lend the element from find, at and Map.get (0e0aba8)

test:
- cover borrowed find, at and Map.get (1388705)

docs:
- give the element where it is from find, at and Map.get (e09f25d)
- mark find, at and Map.get on objects built (9bc7b60)

## v0.4.30

A function can now give back a view of what it was passed: its result type
is `View<T>`, and the caller's name for the result borrows from the
arguments, so the array cannot change in length while it is in use.
`keys()` and `values()` of a `Map` and a `Set` are such views and copy
nothing, and `values()` works on a `Map` of objects. An array can be
sorted, or passed as a `mut` view, while a plain view of it is in use.

feat:
- give back views from functions, Map and Set (7ab2b61)

test:
- cover views as results and views of keys and values (86811af)

docs:
- let a function give back a view, make keys and values views (6c96fd0)
- mark views as results built (dc348f2)

## v0.4.29

A `mut` view writes to its array. It is made with `mut` in front of what
makes the view, as in `const part = mut numbers.slice(1, 3)`, and takes
`part[i] = value`, `reverse` and `sort`, so a part of an array is sorted
or filled in place with no copy. While a `mut` view is in use, nothing
reads or writes the array through another name. A parameter written `mut
part: View<T>` takes one.

feat:
- write to an array through a mut view (6c79135)

test:
- cover mut views and what they exclude (dfd8963)

docs:
- add mut views, bring low-level views in line (0cd84f4)
- mark mut views built (8806f55)

## v0.4.28

A view now has the methods of an array that only read: `at`, `includes`,
`indexOf`, `lastIndexOf`, `join`, `forEach`, `map`, `some`, `every`,
`findIndex` and `reduce`, with `filter` and `find` for numbers and
strings. So `lines.slice(1).map(parse)` works on the part of an array
without copying it first.

feat:
- call the reading methods of an array on a view (e92482c)

test:
- cover the reading methods on a view (06ba705)

docs:
- give a view the reading methods of an array (373386e)
- mark the reading methods of a view built (c9d3645)

## v0.4.27

`slice` now gives a view of an array in place of a copy, for every type of
element: a `View<T>` is where the part starts and how many elements it
has, and nothing is allocated. A view has `length`, `[i]`, `for...of`,
`slice` and `clone()`, is taken by a parameter typed `View<T>`, and
borrows its array: the array cannot change in length while the view is in
use. A view cannot be stored or returned, and `.clone()` gives an array of
its own.

feat:
- give a View<T> from slice (fb2570f)

test:
- cover slice as a view and what a view borrows (c9a4e0a)

docs:
- make slice give a view of any array (00eb72b)
- mark slice as a view built (4900ffb)

## v0.4.26

A value that holds an array can now be compared with `null`, as in `if
(found !== null)` for a `number[]?`. That makes a `Map` with arrays as its
values usable, such as a `Map<string, string[]>` of groups, which did not
compile before.

fix:
- compare a value that holds an array with null (c326a59)

## v0.4.25

A part of a string now shares the bytes of the string it is cut from.
`slice`, `trim`, `first`, `last`, `charAt`, the pieces `split` gives and
the characters of `for...of` copy nothing and allocate nothing, so cutting
a text into lines and fields costs no memory beyond the text. A part keeps
its whole text alive; `part.clone()` gives it bytes of its own so the text
can go.

perf:
- share the bytes of a string with its parts (772da4d)

test:
- cover parts and characters that outlive their string (c8795e0)

docs:
- say a part of a string shares its bytes (bfdf430)
- mark shared parts of strings built (fada41d)

## v0.4.24

`sort` with a function now works in one buffer, which the runtime makes
for the call and frees before it returns, and the docs say so. Before,
each pass of the merge took a new array and every element was copied once
more at the end; now the elements change places inside the array. What a
program prints is unchanged.

perf:
- sort in one buffer, move elements in place (ac57256)

docs:
- say sort works in one buffer (8d8e5e0)
- mark sort in one buffer built (bbf4e87)

## v0.4.23

The docs now state how `Math.round` and `toFixed` round as rules of Jolt's
own, with no reference to another language: `Math.round` gives the whole
number above for a number halfway between two, below zero as well, and
`toFixed` sends a number exactly halfway away from zero. Nothing in the
compiler changed.

docs:
- state the rounding of Math.round and toFixed as Jolt's (fa2f115)
- mark the rule of Math.round written down (927433d)

## v0.4.22

A count now has to be a whole number from zero up. `repeat`, `first`,
`last`, `padStart`, `padEnd` and `toFixed` stop the program with the bug
`invalid-count` for a count below zero, one with a part after the point,
`NaN` or `Infinity`, where before a part was dropped and a length below
zero padded nothing. Positions are unchanged: `at(-1)` and `slice(-2)`
count from the end.

feat:
- stop on a count that is no whole number from zero up (80b2f95)

test:
- cover counts that are no whole numbers (4879f74)

docs:
- make a count a whole number from zero up (3e7da16)
- mark whole counts built (396a040)

## v0.4.21

A number now has one text wherever it is written: `String(-0)`,
`(-0).toString()`, a template and `+` with a string give `-0`, as
`console.log` already printed. `toFixed` always writes fixed digits:
`1e21.toFixed(2)` is `1000000000000000000000.00` and no longer `1e+21`,
and `(-0).toFixed(2)` is `-0.00`.

feat:
- write -0 as -0 everywhere, keep toFixed fixed (4916956)

test:
- expect one text for -0 and fixed digits from toFixed (333909a)

docs:
- give a number one text, keep toFixed in fixed digits (48f3724)
- mark one text for a number built (a5eebe1)

## v0.4.20

`std/fs` now has names of its own: `readText(path)` and `writeText(path,
text)`, which wait and deal in text, beside `exists`. An `IoError` has a
`kind`, one of `"not-found"`, `"denied"`, `"not-text"` and `"other"`, so a
program can decide what to do without reading the message. Importing
`readFile` or `writeFile` is a compile error whose help names the function
to import.

feat:
- rename to readText and writeText, add IoError.kind (c9f5b15)

test:
- read and write with readText and writeText (a175a9c)

docs:
- name readText and writeText, give IoError a kind (06c4d78)
- mark the std/fs names built (fe531fd)

## v0.4.19

A random number now comes from a module: `import { random } from
"std/random"`, then `random()` gives a number from 0 up to 1. `Math` has
no `random`, so every function of `Math` gives the same number for the
same arguments, and `Math.random()` is a compile error whose help names
the import.

feat:
- add std/random, drop Math.random (ae8257a)

test:
- take random numbers from std/random (dbc6e8f)

docs:
- take random from std/random, drop Math.random (82692b0)
- mark std/random built (52de414)

## v0.4.18

`NaN` and `Infinity` are no longer names on their own. The same numbers
are `Number.NaN`, `Number.POSITIVE_INFINITY` and
`Number.NEGATIVE_INFINITY`, and a bare `NaN` or `Infinity` is a compile
error whose help gives the name to write.

feat:
- drop bare NaN and Infinity (23849f8)

test:
- write NaN and Infinity as parts of Number (51a2308)

docs:
- keep NaN and Infinity under Number alone (98b91f7)
- mark bare NaN and Infinity gone (1c5d7b4)

## v0.4.17

`console.log` now writes a value in Jolt's own format: on one line, as it
is written in code, with strings in `"`, and never cut, wrapped or put in
columns. A `Map`, a `Set` and a `Result` can be printed, as `Map { "a" =>
1 }`, `Set { 1, 2 }` and `Ok(4)`. `console.warn`, `info`, `debug` and the
new `trace` are log lines on the error output with their level in front,
and `JOLT_LOG` says how much is logged; `debug` and `trace` are off unless
it turns them on.

feat:
- write values in Jolt's format, add log levels (a1f8915)

test:
- expect Jolt's format for values and the log levels (4071c65)

docs:
- give console levels and Jolt's own format for values (6d2d0d7)
- mark console levels and the value format built (6d29cb9)

## v0.4.16

A program has no `process`. What the system gives it and the way out of it
are imported from `std/os`: `exit(code)` ends the program, and `env(name)`
gives a variable of the environment as a `string?`, beside `args()` and
`program()`. Any `process.x` is a compile error whose help names the
import. Nothing a program did not import reaches the system for it.

feat:
- add exit and env in std/os, drop the process name (02a183c)

test:
- end programs with exit from std/os (a2c6635)

docs:
- take exit and env from std/os, drop process (99dffe3)
- mark the process name gone (35e6981)

## v0.4.15

A number is read from text with `parse` on its type: `number.parse(text)`
gives a `number?`, and `i32.parse(text)`, `u8.parse(text, 16)` and the
other sized types a `T?`. The whole string must be the number, and
anything else gives `null`, which has to be checked or replaced with `??`
before the number is used. `Number(text)`, `parseInt` and `parseFloat` are
compile errors that name the `parse` to write: no failure hides in a
`NaN`, and no junk after a number is read past.

feat:
- add parse on number types, drop Number() and parseInt (2f3c8c1)

test:
- cover parse and the spellings it replaces (f25eed0)

docs:
- read a number from text with parse on its type (bf72553)
- mark text to number built (7b17c4d)

## v0.4.14

A program's arguments come from `std/os`: `args()` gives what was written
after the program's name and nothing else, and `program()` gives the
program's path. The list that put the tool and the program in front is
gone, and `process.argv` is a compile error whose help names `args()`. The
first argument is now `args()[0]`.

feat:
- add args and program in std/os, drop process.argv (3a656a2)

test:
- read arguments with args and program (f8f0f54)

docs:
- take a program's arguments from std/os (afc23fc)
- mark arguments from std/os built (c066c62)

## v0.4.13

The first principle is rewritten by the owner's decision: a TypeScript
developer is welcome through TypeScript's syntax and the method names
typed from memory, and Jolt is its own low-level language, with no copy of
Node's runtime, no hidden allocation, no hidden global state and no
failure hidden inside a value. `docs/decisions.md` records the correction
this asks of the library, row by row. Nothing in the compiler changes in
this release.

docs:
- say what looking like TypeScript means (9bef938)

## v0.4.12

`examples/words.jolt` is a command-line tool written in Jolt: it reads a
file named on the command line, counts its words in a `Map`, sorts them
and prints the most frequent, with a `Result` for a file that cannot be
read. It is checked with every test run. The roadmap says where the
library stands and what each part of it still lacks.

test:
- add a word-count tool and check it stays accepted (8b9e509)

docs:
- say where step 4 stands and what it lacks (3a0161b)

## v0.4.11

`sort` takes a function that compares two elements, as in
`numbers.sort((a, b) => a - b)`, for arrays of anything. Elements the
function calls equal keep their order, as in JavaScript. A program can now
put its results in the order it wants before it prints them.

feat:
- add sort with a function that compares (c88d997)

test:
- cover sort with a function that compares (4eb6d50)

docs:
- say how sort takes a function that compares (9420407)
- mark sort with a comparator built (43c3c60)

## v0.4.10

Tests are here: a `*.test.jolt` file calls `test(name, () => { ... })` at
its top, checks values with `expect(value).toBe(...)` and `toEqual(...)`
from `std/test`, and `jolt test` runs every test file it finds. A failed
check says what was expected and what was there, and the exit code says
whether everything passed. A program's functions can now be tested the way
a TypeScript project tests its own.

feat:
- add std/test and jolt test (1727582)

test:
- cover std/test and the jolt test command (f2bb35a)

docs:
- say how tests are written, run and reported (c65847c)
- mark std/test and jolt test built (aae5253)

## v0.4.9

`Map<K, V>` and `Set<T>` are here, with `size`, `has`, `get`, `set`,
`add`, `delete`, `clear`, `forEach`, `keys` and `values`. They keep
insertion order and compare keys by what they hold, so two objects with
the same fields are one key. `new Map()` takes its types from the place it
goes to. A program can now count, group and look things up by key.

feat:
- add Map and Set (af5232e)

test:
- cover Map and Set (8c8069e)

docs:
- say what Map and Set have (ed7b427)
- mark Map and Set built, list what they lack (0989a7e)

## v0.4.8

A program reads and writes files: `import { readFile, writeFile, exists,
IoError } from "std/fs"` brings in the first module of the standard
library, with a `Result` for everything that can go wrong. The module is
written in Jolt and is only part of a program that imports it. With
arguments, files, strings and arrays in place, a useful command-line tool
can now be written from start to end.

feat:
- add std/fs and imports from library modules (60a12bc)

test:
- cover std/fs and imports from the library (7355387)

docs:
- describe std/fs and where the library is written (3ec0166)
- mark std/fs built (406d1e5)

## v0.4.7

A program reads what it was started with in `process.argv`, which is laid
out as in Node, so the arguments are `process.argv.slice(2)`, and `jolt
run file.jolt a b` passes them on. `process.exit(code)` ends the program
with an exit code, and nothing after it has to be written. A program can
now be a command-line tool that takes arguments and tells its caller how
it went.

feat:
- add process.argv and process.exit (c0707c1)

test:
- cover the arguments and the exit of a program (7ed31a7)

docs:
- say what process.argv holds and what exit does (d05402a)
- mark process.argv and process.exit built (861838b)

## v0.4.6

Arrays have the methods that take a function: `forEach`, `map`, `some`,
`every`, `findIndex` and `reduce`, with `filter` and `find` for arrays of
numbers and strings. They are the first part of the library written in
Jolt itself, so the ownership rules hold for them as for any function: a
callback can change the object it is lent, and one that keeps it, or
changes the array it goes through, is a compile error. A program can now
work through its data the way TypeScript code does.

feat:
- add forEach, map, filter, find, some, every, reduce (bce80db)

test:
- cover the array methods that take a function (22b1ae1)

docs:
- say how array methods take a function (d928b0c)
- list the array methods that take a function (fcc9001)

## v0.4.5

Arrays have more of their methods: `at`, `includes`, `indexOf`,
`lastIndexOf`, `shift`, `unshift`, `reverse`, `sort` for strings, and
`slice` and `concat` for arrays of numbers and strings. A search gives
`null` when it finds nothing, and comparing one with `-1` is a compile
error with the fix. A program can now search an array, take from both of
its ends and cut a part out of it.

feat:
- add at, includes, indexOf, shift, reverse, slice, concat (3491c73)

test:
- cover the array methods that take no function (378b059)

docs:
- say what the array methods without a function do (d374b70)
- list the array methods built (78bfd89)

## v0.4.4

`Math` is here with the functions and numbers it has in JavaScript:
rounding, roots and powers, logs, the functions of an angle, `min`, `max`,
`random`, `Math.PI` and the rest, and `Number` holds `MAX_SAFE_INTEGER`
and its other numbers. A module-level constant can be made from them. A
program can now do the arithmetic a calculation needs beyond the
operators.

feat:
- add Math and the numbers Number holds (188a639)

test:
- cover Math (1d38960)

docs:
- list what Math has (63b300c)
- mark Math built (48361f3)

## v0.4.3

A number is read from text with `Number`, `parseFloat` and `parseInt`, and
a value is written as text with `String`, `toString` and `toFixed`, each
giving what it gives in JavaScript. `NaN` and `Infinity` are written by
name, and `Number.isNaN`, `Number.isFinite` and `Number.isInteger` ask
about a number. A program can now take numbers out of the text it is given
and print its results with the digits it chooses.

feat:
- add Number, parseInt, parseFloat, String and toFixed (c113b21)

test:
- cover numbers from text and text from values (f29a774)

docs:
- say how a number is read from text and written as text (8ae165c)
- mark number and text conversions built (8a51015)

## v0.4.2

A string has positions: `indexOf` and `lastIndexOf` give a `StringPos`, or
`null` when nothing is found, and `slice`, `charAt`, `next` and `prev`
take one, with `start` and `end` for the two ends. A position is never a
number, and one that does not fit the string it is used on stops the
program. A program can now find text in a string, cut around it and walk a
string character by character in either direction.

feat:
- add StringPos with indexOf, slice, charAt and steps (72156d7)

test:
- cover positions in a string (80ab9a5)

docs:
- say how positions in a string are found and used (f212a28)
- mark string positions built (e848708)

## v0.4.1

Strings have their methods: `includes`, `startsWith`, `endsWith`, `trim`,
`toUpperCase`, `toLowerCase`, `repeat`, `padStart`, `padEnd`, `replace`,
`replaceAll` and `split`, with `first`, `last` and `byteLength`, and
`for...of` goes through the characters of a string. `join` puts an array
of strings, numbers or booleans together as one string. A program can now
take a line of text apart, clean its pieces and put them together again.

feat:
- add methods, join and for...of over characters (43b81ec)

fix:
- free unnamed array when for...of returns (a38bd98)

test:
- cover string methods, join and character loops (80f83d8)

docs:
- say what the methods of strings and join do (b692f80)
- mark string methods built (d4ce027)

## v0.4.0

Arrays are here: `T[]` is written with `[...]`, has a `length`, is read
and written by index, grows with `push` and shrinks with `pop`, and
`for...of` goes through it. An array holds numbers, strings, objects or
other arrays, is printed as Node prints it, and follows the ownership
rules: it moves like an object, a loop borrows it, and reading past its
end stops the program.

feat:
- add T[] with push, pop, indexing and for...of (3527c8b)

test:
- cover arrays, their elements and for...of (6888d13)

docs:
- how arrays are indexed, owned and looped over (55aec78)
- start step 4 with arrays (5a1e89a)

## v0.3.14

Milestone 3, abstraction, is closed. A program can now be structured with
classes that hold one another, functions written against an interface or a
type parameter, errors that are passed up or dealt with, cleanup on every
path, and constants worked out while compiling. The roadmap lists what the
step leaves and which later step builds each part.

docs:
- close step 3, list what it leaves (dfd214f)

## v0.3.13

An object with a cleanup can now move and be kept: given to another
variable, passed to a function that keeps it, or held in a field of
another object, it is cleaned up exactly once, by whoever owns it last. A
class can so hold the resources it works with, and they are closed with
it, after its own cleanup.

feat:
- move and keep objects with a cleanup (8cd8557)

test:
- cover moved and field-held cleanup objects (e686b43)

docs:
- who cleans up an object that moves (2ba0a71)
- mark cleanup moves and fields built (e16fb50)

## v0.3.12

An interface can now extend others and has their fields and methods with
its own. A `type` and an interface with fields alone can have type
parameters, as in `type Pair<A, B> = { first: A; second: B }`, and a
generic function finds what its type parameters are from the fields of an
object it is passed.

feat:
- interfaces that extend, types with type parameters (b598308)

test:
- cover interface extends and generic types (ebf2750)

docs:
- what an interface that extends another asks for (594b2b0)
- mark interface extends and generic types built (da121b5)

## v0.3.11

A module-level `const` is now worked out while compiling. It can join
strings and call the functions of the file, which the compiler runs
itself, loops and recursion included, and the result is written into the
program. A value the program would stop on, such as a sum that does not
fit its type, is a compile error that names the place it would stop at.

feat:
- work module constants out while compiling (31dfad0)

test:
- cover constants worked out while compiling (ed556b8)

docs:
- a constant that cannot be worked out (5340e25)
- mark compile-time constants built (9e9e1bc)

## v0.3.10

A class can now have type parameters, as in `class Box<T>`. `new Box(5)`
makes a box of numbers and `new Box("five")` a box of strings, each with
fields and methods of that type and nothing boxed, and the type is written
`Box<number>`. Generic functions and generic classes work together: a
function can return a `Box<T>`, and an argument that is a `Box<string>`
says what `T` is.

feat:
- add classes with type parameters (ffe15ba)

test:
- cover classes with type parameters (52bc7e8)

docs:
- how new says the types of a generic class (6f080b1)
- mark generic classes built (0f0ddeb)

## v0.3.9

A type parameter can now extend an interface or an object type, as in
`function larger<T extends Shape>(a: T, b: T): T`. Inside the function a
value of type `T` has the fields and methods that type names, a call is
checked to use `T` with a type that has them, and what the function
returns keeps the type the call passed.

feat:
- let a type parameter extend an interface (c5ed6d3)

test:
- cover extends on a type parameter (a3ba21a)

docs:
- what extends gives a type parameter (b32749c)
- mark extends on type parameters built (2acefb1)

## v0.3.8

A function can now have type parameters, as in `function
identity<T>(value: T): T`. It is checked as it is written, where a value
of type `T` can only be passed on, kept and returned, and it is compiled
once for each set of types it is called with, so nothing is boxed. A call
says what each type parameter is with its arguments, with what a passed
function returns, or with types written after the name.

feat:
- add functions with type parameters (5783fec)

test:
- cover functions with type parameters (717574a)

docs:
- what a type parameter is at a call (7206463)
- mark generic functions built (6bb4271)

## v0.3.7

A function can now take an interface as the type of a parameter and be
called with an object of any class that has what the interface asks for.
The function is compiled once for each class it is called with, so a call
through an interface costs what a direct call costs, and the ownership
rules see what each class really does. A program can so be written against
what a value can do and not against one class.

feat:
- take any fitting class as a parameter (16c6a30)

test:
- cover parameters of an interface type (389ec2b)

docs:
- a class is passed where an interface is asked for (de8a3cd)
- mark interface parameters built (92cf753)

## v0.3.6

An interface can now declare methods, and a class written `implements` is
checked against it: every field and method is there with the same types,
and no method changes or keeps more than the interface says. A method says
what it does to its object with `mut this` or `own this` before its
parameters, in an interface and, as a checked promise, in a class. Values
whose type is an interface with methods come next.

feat:
- declare methods and check implements (0bc4c63)

test:
- cover implements and modes on this (0928bce)

docs:
- modes on this and what implements checks (da67831)
- mark implements built (3f2ae7c)

## v0.3.5

A class can now clean up after itself: a method written
`[Symbol.dispose]()` runs when the variable that owns the object ends, on
every way out of its block, including the early return that `try` makes. A
program can so open something, use it, and rely on it being closed whether
the work succeeds or fails, with no `finally` and nothing to remember.
Such an object is lent to functions and returned to the caller; other
moves of one are not built yet.

feat:
- run [Symbol.dispose] when the owner ends (6fa7a97)

test:
- cover cleanup with [Symbol.dispose] (8108ffa)

docs:
- say where a cleanup runs (d6ef8b1)
- mark cleanup built (a789d1a)

## v0.3.4

`catch` can now be followed by an arrow that works out the value to fall
back to: `parsePort(text) catch (e) => { ...; return 8080; }`. The arrow
owns the error, uses the variables around it as any closure does, and
`return` inside it gives the value while the function around it goes on.
`try` and `catch` are also checked together with `await`, and a promise
given to either is reported with the `await` to add.

feat:
- add catch with an arrow function (8689708)

test:
- cover catch arrows and await with try and catch (c7a919c)

docs:
- arrow after catch, try and catch with await (4013bca)
- mark catch arrows built (f063587)

## v0.3.3

A union can now hold the objects of classes, and `instanceof` tells them
apart: `e instanceof ParseError` narrows `e` to that class where it holds
and to the rest of the union where it does not. A function can so return
`Result<T, IoError | ParseError>`, `try` calls that fail with either, and
a `catch (e)` block can deal with each error by its class. A union may
also hold classes beside plain objects.

feat:
- add instanceof for unions of classes (33aa434)

test:
- cover unions of classes and instanceof (33c928a)

docs:
- unions of classes told apart by instanceof (31643ef)
- mark instanceof built (f62ddcf)

## v0.3.2

Error handling arrives: a function returns `Result<T, E>` with `Ok(value)`
or `Err(error)`, `try` passes an error up to the caller, and `catch` falls
back to a value or runs a block that leaves. A `Result` that nothing looks
at is a compile error, `panic("...")` stops the program with its message
and line, and `main` can return a `Result`.

feat:
- build Result, try, catch and panic (8f03632)

test:
- results, try, catch and panic (a343d3f)

docs:
- what a Result is and how main fails (045afd7)
- results are built (82e417b)

## v0.3.1

Classes gain the rest of their everyday forms: constructor parameters that
are fields (`constructor(public radius: number)`), `static` methods and
constants, and getters and setters. An object of a class is now printed
with its class name, as in `Point { x: 1, y: 2 }`, the way Node prints it.

feat:
- print an object of a class with its class name (ed0d4d2)
- build parameter fields, static, getters and setters (3bdaeaf)

test:
- objects of a class (48c39bf)
- parameter fields, static, getters and setters (9d81241)

docs:
- how an object of a class is printed (a0fc7bf)
- objects of a class are printed (96bfcaf)
- parameter fields, getters and setters (90d0688)
- more of classes is built (8fd2304)

## v0.3.0

Milestone 3 starts with classes. A class with fields, a constructor and
methods is made with `new`, is a type of its own, and its methods are
checked against the ownership rules with `this` as the object they are
called on. `private` and `readonly` are checked, and a constructor has to
give every field a value before it uses `this`.

feat:
- build fields, constructors, new and methods (e9fa503)

test:
- constructors, methods, private and readonly (2f2a845)

docs:
- how a constructor and a method are checked (e456ab4)
- classes are started (fa3524f)

## v0.2.28

Milestone 2, ownership, is finished with this release. It fixes a result
that was left with freed strings when a function returned an `own`
parameter whose strings were built while the program ran. The roadmap now
lists what step 2 leaves for steps 3 and 4, each of which stays
`not-built-yet` until then.

fix:
- copy an own parameter that is returned (df27ced)

docs:
- where step 2 ends (da9a03b)
- step 2 is built (1e45750)

## v0.2.27

An object made for a call now lives as long as the result that borrows
from it, so `const top = older(makeUser(), ann)` is accepted and `top`
cannot leave the function. An `async` function that returns a parameter
takes the object over and gives it back as an owned result. `spawn` takes
the function that a call returns.

feat:
- keep an object made for a call under its borrow (8ad6333)

test:
- temporaries under a borrow, async returns, spawn of a call (3c4957e)

docs:
- temporaries under a borrow, and what a task returns (ebd5f81)
- temporaries and async returns are built (5d085a3)

## v0.2.26

Closures can be written in more of the ways TypeScript has: a `const` with
a function type, a function declared inside a function, `let f = () =>
...` and `f = other`, `const g = f` as a second name, and `adder(2)(3)`. A
closure can now give a variable around it a new object and return a borrow
of what it uses. A function that a `let` keeps takes its variables, and a
closure uses only what is declared above it.

feat:
- build closures in more forms (3f4f0df)

test:
- closures declared, kept and called in more forms (533d695)

docs:
- where a function is a closure and where it is kept (f3fd353)
- more closure forms are built (1e254fb)

## v0.2.25

Six corners of the ownership rules are closed. A `const` of a wider type
(`const maybe: User? = user`) or of a picked object (`const chosen = first
? a : b`) owns the object, an `own` parameter can be given a new object, a
function that calls itself can return a borrow, and a `switch` that covers
every value no longer counts as one that may match no case. Two cases that
were `not-built-yet` are now real errors: a parameter that a function both
keeps and returns, and an object that a later argument or an assigned
value can replace before it is used.

feat:
- close six corners of the ownership rules (0a143aa)

test:
- owning names, own parameters, replaced objects (cb10095)
- a const of a picked object is built (17813d8)

docs:
- names that own, and objects replaced before use (374f67c)
- ownership corners closed (c9dad2e)

## v0.2.24

`let b = a` is now accepted for an object inside a function: the object
moves into `b`, as it does with `b = a`, and `b` can be given another
object later. A use of `a` after that line is `used-after-move`.

feat:
- move a named object into a let (274ab83)

test:
- names declared with let (b281b96)

docs:
- a let name owns its object (0f01257)
- a let name owns its object (6f76973)

## v0.2.23

The function of a task that is started with `spawn` and not awaited there
can now return an object it took from the code around it. The object moves
out with the result, so `const back = await worker` gives it back.

feat:
- let a named task return an object it took (a65092b)

test:
- a named task returns what it took (bd0a73a)

docs:
- a named task returns what it took (e1842de)
- a task returns what it took (c2d6810)

## v0.2.22

A `Promise<T>?` that a function owns must now be awaited or handed on like
any other promise, on every way through the code where it can hold one. It
holds nothing where it was given `null` or where an `if` compared it with
`null` and found it so.

feat:
- report a Promise<T>? not awaited on every path (27552d8)

test:
- promises that may be null (239d865)

docs:
- say when a Promise<T>? must be awaited (1eab14a)
- optional promises are checked (c0630c2)

## v0.2.21

`spawn` now takes a function that a variable holds, as well as one written
in place. `await spawn(next)` calls the function and leaves it with its
owner; any other `spawn(next)` moves it into the task, so a later call of
`next` is `used-after-move`.

feat:
- pass spawn a function a variable holds (9a15402)

test:
- spawn with a held function (f08dbf5)

docs:
- say how spawn takes a held function (3b8308e)
- spawn takes a held function (469c31b)

## v0.2.20

A closure can now be `async`: `const job = async () => { ... }` is called
by its name, and `await job()` runs it with its variables where they are.
Any other call of it starts a task that takes those variables, as `spawn`
does. A promise that a closure's call gives and another call only borrows
is now reported as not used.

feat:
- check async closures called by name (b1df5c8)

fix:
- report a lent promise from a closure call (c8b01d9)

test:
- async closures awaited and named (0eb8af2)

docs:
- say how async closures are checked (3972996)
- async closures are checked, rule B waits (da7c7ff)

## v0.2.19

`spawn` is now checked: it takes one function that takes nothing and gives
a `Promise` of what the function returns. With `await` right before it the
function runs as a call and may change the variables around it; anywhere
else the task takes those variables, and reading one or giving it a new
value afterwards is `used-after-move`. A task started in a `for` loop
keeps that round's value of the loop's variable.

feat:
- check spawn (3b5bef2)

test:
- tasks started with spawn (6976710)

docs:
- say how spawn is checked (b2117dd)
- spawn is checked (9bb4726)

## v0.2.18

A promise that a function owns must now be awaited, returned, stored or
passed to a function that takes it over, on every way to the function's
end. That covers a promise in a variable, one taken over as a parameter
and one with no name that is only lent to a call, so a task can no longer
be cancelled just because one path forgot it. The error is
`unused-promise`, and it shows where the promise is awaited on some paths
only.

feat:
- report a promise not awaited on every path (6cf09a6)

test:
- await the looped promise on every path (2791dc0)
- promises named and not awaited (2bfe3d9)

docs:
- say which promises must be awaited (dbed17a)
- named promises are checked (b367b86)

## v0.2.17

The compiler now checks tasks: an `async` function gives a `Promise<T>`,
and `await` waits for one and uses it up. A call that `await` stands right
before lends what it is passed, and any other call of an `async` function
moves what it is passed into its task, so a later use of the object is
reported. Nothing runs a task yet, so `jolt check` accepts such a file and
`jolt build` says that running it is not built.

feat:
- check async functions, Promise and await (b0e9f81)

test:
- tasks awaited, named and passed (65470c8)

docs:
- say how tasks are checked (236b619)
- tasks are checked, not run (b105054)

## v0.2.16

A function can now return a closure, a declared function or a function it
holds, and the caller keeps it in a variable: `const next = counter()` and
then `next()`. The closure takes the variables it uses with it, and the
variable that holds it owns it like any object, so it can be called, lent
to a function that takes a callback, given a second name and moved on.
Before, a closure could only be called by its own name or passed straight
to a call.

feat:
- return a closure and hold it in a variable (230bb86)

fix:
- name a callback in backticks in a count message (032b310)

test:
- the message for a callback called with too few (55b9c79)
- closures returned and held in variables (390f4dc)

docs:
- say how a kept closure is held (83f4b09)
- returned closures are built (b214311)

## v0.2.15

A closure passed to a function can now return a number whose type is still
open, such as a counter declared with `let total = 0`. The function type
it is passed as decides the number's type, the way any other use does.
Before, such a closure was refused with a message that named the same type
twice.

fix:
- let a wanted result decide a passed function's number (7c51803)

test:
- a callback's result decides a number (5a6d72a)

## v0.2.14

A closure that gives a variable away can now be passed to a function. The
variable moves at that call, and the function must call its callback once
at most on every way through its code. A function that calls it twice,
calls it in a loop or passes it on to one that does is reported, with the
second call shown.

feat:
- pass a closure that keeps a variable (cc6114a)

test:
- closures that keep, passed to functions (8eae9cc)

docs:
- say where a closure that keeps is passed (1428404)
- closures that keep are passed to functions (48e9f98)

## v0.2.13

A closure can now be passed to a function. A parameter is written with a
function type, as in `visit: (user: User) => void`, and a call passes it a
function written in place, a closure by its name, a declared function or a
callback of its own. The function changes an object it hands to its
callback only when the callback does, so one `each` serves closures that
read and closures that change, and a closure that changes or keeps an
object the same call lends to the function is reported.

feat:
- pass a closure to a function (272c772)

test:
- closures passed to functions (1e9b9f6)

docs:
- say how a function with a callback is checked (00406a3)
- closures passed to functions are built (6317e5e)

## v0.2.12

A `const` declared with a function inside a function is now a closure that
is called by its name. It uses the variables around it where they are, so
a counter, a helper that changes local state and a small local function
are written as in TypeScript. Each call is checked for what the body does:
a closure that changes an object a name borrows, gives an object away
twice, or is called after an object it uses has moved is refused with a
message that points into the closure.

feat:
- call a closure declared in a function (7d638ed)

fix:
- offer no new value through a const (2aea7bb)

test:
- closures called by their name (fc6d875)
- expect no fix that assigns to a second name (cf7d8c2)

docs:
- say when a local closure uses its variables (56f7824)
- closures called by their name are built (2ae2e11)

## v0.2.11

`mut` and `own` before a parameter and `ref` before a result type are now
checked, where before they were refused as not built. A function can take
an argument over with `own` and hand it, or a part of it, back as the
caller's own object, and a library can promise with `mut` or `ref` what
its callers may rely on while the body changes.

feat:
- check `mut`, `own` and `ref` where written (8785b8f)

test:
- modes written on parameters and results (b6ff60f)

docs:
- say what a written mode promises (8a45296)
- note written modes and what they leave out (8bfa6de)

## v0.2.10

A review of borrowed results found programs the compiler accepted and then
ran wrongly, and this release closes them: a function no longer returns as
a borrow a name that can stand for one of its own objects, a result
borrowed from a `null` argument stays readable after the caller returns,
and a call that changes a source is reported when it is also passed a
number read through the borrow. A check on a result name now survives a
change to one of that name's own fields.

fix:
- keep a borrow of `null` in a place that lasts (6282fc4)
- return a borrow only of what was passed (504e558)
- take a result for a borrow only when it is one (fc5094f)

test:
- borrowed results at their edges (6e4c9f2)

docs:
- say when a named result is returned as a borrow (3fe0077)

## v0.2.9

An object picked with `? :` or `??` between objects that have a name is
now used from the side that is picked: it can be lent to a function that
changes it, moved into a field, or returned as a borrow, and every
ownership rule holds for each side. Before, such a pick was refused unless
one side was a new object. A second name for a picked object is still not
built.

feat:
- use an object picked with `? :` or `??` (f5d842e)

fix:
- let a result with no source be kept (028d724)

test:
- expect a picked object refused only when named (42f45a9)
- objects picked with `? :` and `??` (f3c1f15)

docs:
- say how a picked object is used (39d9fd2)
- note picked objects and what they leave out (be5fe3a)

## v0.2.8

A borrowed result no longer needs a name before it is used. It can be
passed on to another function, changed through and returned where the call
stands, as in `move(homeOf(user), "paris")`, `homeOf(user).city = "rome"`
and `return homeOf(user)`, and a `const` can name a part of it. Until its
one use, what it borrows from may be read and may not be changed, and a
message writes such a result as its call, `homeOf(…)`.

feat:
- use a borrowed result where the call stands (c94f80f)

refactor:
- write a path in one place (765fe0d)

test:
- borrowed results used with no name (e5bef1b)

docs:
- say how a result with no name is borrowed (a73d83a)
- drop the need to name a borrowed result (70b0c98)

## v0.2.7

A function can now return a parameter or a part of one, and the caller
gets a borrow of the object where it is kept, with no copy made. The
result is read where the call stands or given a name with `const`, and
that name protects every argument it can come from while it is in use.
Keeping a borrowed result is the new error `moved-out-of-borrow`, and a
result that is a borrow on one path and a new object on another is
`mixed-result`; both show `.clone()` as the fix.

feat:
- let a function return a borrow (1b96c64)

test:
- functions that return a borrow (aac9297)

docs:
- say what a borrowed result is and may do (2dd8deb)
- note borrowed results and what they leave out (ec734fc)

## v0.2.6

Comparing an object with a value that changes it as it is worked out, as
in `a === bump(a)` or a `case bump(a):` in a `switch (a)`, is now a
`not-built-yet` error. Before, the comparison silently used what `a` held
before the change.

fix:
- refuse comparing an object with a value that changes it (3465b42)

## v0.2.5

A field of an object that a call or a literal has just made can be passed
to a function again, as in `show(load().home)`. v0.2.4 refused it together
with the objects picked with `?.`, which it was right to refuse.

fix:
- lend a part of a new object again (2837400)

test:
- field of a new object lent (19cfda6)

## v0.2.4

A review of the ownership checks found programs that were accepted and
then read freed memory or lost a change, and this release rejects them: an
object passed twice behind an unrelated argument, an argument that moves
an object the same call was already lent, and a name given a new object
only in a later `case` or on the right of `||=`. Programs that were
wrongly rejected are now accepted: a check such as `if (user.nick !==
null)` holds past `console.log(user)` and `user.clone()`, a string passed
on to a function that keeps objects is a copy, and code after `return`
keeps nothing.

fix:
- read files to the end when tagging a release (1532301)
- keep narrowing past console.log and clone (b6b7908)
- refuse lending a picked or widened object unsafely (90129d0)
- close gaps in move and call checks (03cf7b7)

refactor:
- places a name can stand for (16af5ad)

test:
- calls, cases and uses found in review (f8e940b)

docs:
- when a call uses what it is passed (4e82898)
- note picked arguments and switch without default (cd03ebb)

## v0.2.3

A `const` can now be a second name for an object or for a field of one:
after `const cfg = app.config`, a change through `cfg` is a change to
`app.config`, with no copy made. The object is protected while the name is
in use: changing it, moving it or giving its variable a new object is an
error that shows where the borrow starts and where it is next used. A
second name that is kept takes the object over, and a check such as `if
(a.nick !== null)` ends at a change through any name of the object.

feat:
- const second names with borrow checks (51c2d8f)

test:
- second names and borrows in use (35c8ef1)

docs:
- second names, and what protects their object (db04d24)
- note const second names (10f1bbc)

## v0.2.2

A check such as `if (user.nickname !== null)` now holds after `user` is
passed to a function that only reads it, where before any call with `user`
ended it. A call still ends the check when the function changes its
parameter, directly, through `!`, or by passing it on to a function that
does.

feat:
- keep narrowing past a call that only reads (41700ee)

refactor:
- read the flows before the types (e0ca972)

test:
- narrowing at calls that read and that change (da1c8ef)

docs:
- keep narrowing past a call that only reads (259bf6e)
- note narrowing past reading calls (e22e661)

## v0.2.1

The compiler now works out which parameters a function changes, from its
body and the functions it calls. With that, one object can be passed for
two parameters of a call when the function only reads them, and is
reported as `passed-twice`, with the line that changes it, when the
function changes or keeps either.

feat:
- check the objects one call is passed together (5b7cd83)

test:
- one object passed for two parameters (6bd5059)

docs:
- let one object be read through two parameters (136cb1f)
- note the check of a call's arguments (d92290d)

## v0.2.0

First release of the ownership milestone. A named object can now be stored
in a field or a new object, or passed to a function that keeps it: it
moves there, and the compiler reports any use of the old name after the
move, with the place it moved and a fix. Which parameters a function keeps
is worked out from its body, and `clone` gives a separate copy of an
object.

feat:
- add clone for objects (52b78bf)
- track moves of named objects (b1b5676)

refactor:
- give the path an expression names its own module (a0e95f8)

test:
- moves, uses after them, clone (2bf494c)

docs:
- say where a moved object is gone (11e5eef)
- close core, start ownership (e373472)

## v0.1.54

Fixes what a review of the last releases found. A `%d` that `? :` puts
into joined text is now caught, a `typeof` check joined to a `null` check
narrows, a check holds in a `switch` case though a later case ends it, and
an object literal for a union is told by a checked variable. `===` no
longer takes an `enum` beside a plain number or string in any form,
built-in type names cannot be declared again, and long chains of checks
are checked in a fraction of a second where they took half a minute.

fix:
- find a format a choice puts in joined text (b71bc7b)
- pick a union's object by a checked variable (54c36cf)
- narrow by a check joined to a null check (cde5f73)
- keep a check in a case another case ends (4292d19)
- reject === of an enum and a plain value (1d10bb1)
- say when its layout would nest too deep (4765d65)
- count only the arguments a call must give (198d1f7)
- reject built-in type names and nested export (a19907a)
- take T | null and name a bad enum value (0a93717)

perf:
- work out a chain of checks once a level (7f65dd8)

test:
- a format joined from a chosen piece (36b9b18)
- literal told by a variable, beside a fixed field (58c80bc)
- a check joined to a null check (645b21d)
- checks across the cases of a switch (36ee42b)
- === beside a number or a string (0d971ab)
- a layout nested too deep (02ea766)
- count of arguments that may be left out (cd53964)
- a chain of 200 checks on one union (a977fb2)
- built-in type name, export in a function (ce14636)
- Level | null, a member that is true (bf90317)

docs:
- say === takes an enum only beside its own (9ee1af0)
- say a layout can nest too deep (fc76759)
- keep built-in type names, export at top only (4381800)
- list small things known and not done (593124a)
- record enum compare, type names, export, fmt depth (cf81d52)

## v0.1.53

`div`, the division that gives a whole number, now takes a value of an
`enum` stored as an integer type on either side, as in `Heat.Warm.div(2)`.
Before, the call was reported as not built.

fix:
- take an enum's value under div (ce8e89a)

test:
- cover div on an enum value (3190c57)

docs:
- say div takes an enum stored as an integer (71d3f2e)

## v0.1.52

An `enum` may now name the integer type its values are stored as, as in
`enum Level: u8 { Low, Mid = 5, High }`. A `Level` then takes one byte in
a variable and in a field and is used as a `u8` where a number is asked
for, and a member that does not fit the type is a compile error. A value
of any `enum` of numbers is now also taken by `as` and by `+=` and the
like.

feat:
- store an enum as its written integer type (46c9a1a)

fix:
- take an enum's value under as and op= (fe9bb38)

test:
- cover enums stored as an integer type (425a0bc)
- cover as and op= on an enum value (6d56576)

docs:
- say what compiles today (2c3bfbe)
- let an enum name its integer type (361b776)
- say an enum value takes as and += (8837f94)
- note the way from a number to an enum (4d8906a)

## v0.1.51

The right side of `??` may now be a string or a type that a check has
ruled out of the left side, as in `mode ?? "auto"` after `mode === "auto"`
returned early. The result is what the left side is declared to hold.

fix:
- take a ruled-out literal after ?? (935a202)

test:
- a fallback that a check ruled out (909b535)

docs:
- what the right side of ?? may be (443b060)
- drop the note on ?? after a check (9601e3f)

## v0.1.50

A check on an assignment now narrows the variable when it asks for the
`typeof` of the value or for the field that tells the objects of a union
apart, as in `while ((shape = next()).kind === "circle")`. Before, only a
comparison of the assignment itself did.

fix:
- narrow by a check on an assignment's field (72bcdd2)

test:
- checks on the field and typeof of an assignment (676b26f)

docs:
- a check on a field or typeof of an assignment (13f8675)
- drop the note on checks of an assignment (370a9d6)

## v0.1.49

A `? :` or `??` between two objects that have a name is now reported once
where it is assigned or returned. It was reported a second time as a move
of the same value.

fix:
- report a moved value with an error once (56a3699)

test:
- one error for a choice between named objects (dbbae1d)

## v0.1.48

`console.error`, `console.warn`, `console.info` and `console.debug` are
built. Each writes the line `console.log` writes, `error` and `warn` to
the program's error output and the other two to its output, so a program
can now report a problem apart from what it prints.

feat:
- console.error, warn, info and debug (44cc145)

test:
- error and warn go to the error output (c5c0632)

docs:
- console.error, warn, info and debug (7f779a5)

## v0.1.47

An object written after `===` or `!==` may now leave out a field that may
be `null`, as an object written anywhere else may, so `user === { name:
"ada" }` compares with a `User` whose other fields are `null`.

fix:
- let a literal after === leave out a T? field (7d86a89)

test:
- literal after === with a field left out (f95ad98)

docs:
- a literal after === may leave out a T? field (6674f4a)
- note two checks that do not narrow yet (417abbd)

## v0.1.46

Two checks joined by `||` now narrow a value to the two types, strings or
objects they name, and so does leaving early where a value is neither. An
object or `null` now goes where a wider union or `null` is asked for, a
union's object literal may take its first telling field from a name, and a
`type`, `interface` or `enum` declared inside a function no longer stops
the build. A `%d` in text that a `console.log` call joins or chooses is
now reported as one written whole is.

fix:
- narrow by either of two checks (e3a29ba)
- fit an optional object in a wider optional (05ddc46)
- pick a union's object by any telling field (d781b41)
- find a format in joined or chosen text (9b38022)
- pass over a type declared in a function (22e72df)

test:
- either of two checks, wider optional, local types (972ffaa)

docs:
- a format joined or chosen in the call (46bc3ec)

## v0.1.45

Code nested thousands of levels deep, such as one chain of 4,000 `+` or
2,000 blocks inside one another, is now compiled and formatted where it
stopped the compiler before. Past 5,000 levels the compiler reports
`nested-too-deep` at the place and says how to split the code.

fix:
- report code nested too deep (211801b)

test:
- nesting limit and long chains (6e53c37)

docs:
- limit how deep code nests (980932e)

## v0.1.44

An `enum` can now be declared, with members that are numbers or strings. A
member is a value of its enum, is used as a number or a string where one
is asked for, and a `switch` on an enum must have a case for each member.

feat:
- enums of numbers and of strings (67cb47c)

test:
- members, use as a value, switch (2f5f05d)

docs:
- enums (523fc52)
- enums are built (7b40471)

## v0.1.43

A parameter can now have a default, as in `function greet(name =
"world")`. The default is used when a call leaves the argument out or
gives `null`, it may use the parameters before it, and a literal default
gives the parameter its type.

feat:
- parameters with a default (395ffe3)

test:
- parameters with a default (b65fade)

docs:
- parameters with a default (1ea2891)
- list enums and rest parameters as not built (fa64d56)

## v0.1.42

`console.log(user, rename(user))` now prints `user` with its new name, as
TypeScript does. Before, the object was printed as it was before the call
that changed it.

fix:
- print object with changes of later arguments (2f25b00)

test:
- object changed by a later argument (2bef26b)

docs:
- object printed after every argument is worked out (6ee8de5)

## v0.1.41

A union can now hold objects beside other types, as in `Point | string`.
`typeof` says `"object"` for the object and narrows to it, and the value
is printed, compared, lent to functions and kept in fields like any other
union.

feat:
- unions hold objects beside other types (4907e20)

test:
- objects beside other types (c7c6527)

docs:
- unions of objects and other types (b0cf2bf)
- unions of objects and other types are built (3b9ea96)

## v0.1.40

A `switch` can now be on an object, on a union of objects and on an object
that may be `null`. It compares contents with each `case`, as `===` does,
and an object written as a `case` is checked as an object of the switched
type.

feat:
- allow switch on an object (e0ea5c2)

test:
- switch on objects (f0b8eab)

docs:
- switch on an object compares contents (0ddb924)
- switch on an object is built (66458bd)

## v0.1.39

`jolt run` now says when the system stopped the program, as it does after
a memory fault, and ends with 128 plus the number of the signal. Before,
it ended with 1 and printed nothing.

fix:
- report a program stopped by a signal (9703507)

docs:
- say how jolt run ends (a201f69)

## v0.1.38

After a check has ruled out an object of a union, the field that tells the
objects apart has only the values of the objects that are left. So a
`switch (shape.kind)` after `if (shape.kind === "dot") return` needs no
case for `"dot"`, where before it was rejected with `missing-case`.

fix:
- type the telling field by the objects left (48e4ba0)

test:
- cover the telling field after a check (a78c300)

docs:
- say what the telling field holds after a check (5c62041)

## v0.1.37

`shape?.kind` now reads the field that tells the objects of a union apart
from a value that may be `null`, and where `shape?.kind === "square"` is
true the value is that object. Messages about assigning a field of a union
before a check now say "assigned", and name the object in which the field
is `readonly`.

fix:
- read the telling field through ?., and say what an assignment did (5dba0b0)

test:
- cover ?. on the telling field and assignment messages (ad83ddd)

docs:
- say ?. reads the field that tells objects apart (beb1ad4)

## v0.1.36

A set of strings that has a name now keeps the types written beside it:
with `type Order = "asc" | "desc"`, an `Order | number` holds a number
too. Before, it was read as `Order` alone, and a number was rejected.

fix:
- keep other types beside a named set of strings (5d5ec5d)

test:
- cover a named set of strings in a union (807e96b)

## v0.1.35

Fixes a memory-safety bug: a union of objects used as another union of the
same objects, told apart by a different field, read one object as another
and could crash. An object now has one label in every union that holds it,
and each field with a value of its own in every object, such as `kind` and
`ok` together, is read before a check and narrows.

fix:
- give an object one label in every union (d5a4ab8)

test:
- cover objects held by two unions (2944c83)

docs:
- say a union's label stands for its object (d72d42c)

## v0.1.34

The objects of a union can now be told apart by a whole number, as `{
code: 200; body: string } | { code: 404 }`. A field written with the type
of one number is a `number` that always holds it, and `reply.code === 200`
or a `case 200:` of `switch (reply.code)` shows which object a value is.

feat:
- fields typed as one number, and unions told apart by them (defc62d)

test:
- cover objects told apart by a number (5ef68b7)

docs:
- tell objects of a union apart by a whole number (0bfb2df)
- drop number-told unions from not built (0b0bbd1)

## v0.1.33

A check now narrows a union that may still be `null`: where `typeof x ===
"string"` is false on a `string | number | null`, `x` is a `number?`, so
`x ?? 0` and `x!` give a number without a second check. The same holds for
a check of one string of a set, as `width !== "auto"` on a `Width?`.

feat:
- narrow a union that may be null (60a7e05)

test:
- cover checks on a union that may be null (124422a)

docs:
- say a false check leaves null in a union (84f0cb8)
- drop number? after typeof from not built (39ed9bc)

## v0.1.32

A check on a fixed set of strings now narrows it: where `order === "asc"`
is true, `order` is an `"asc"`, and where it is false it is one of the
other strings. A `switch` after such a check needs cases only for the
strings that are left, and in a union such as `"auto" | "full" | number`,
ruling out `"auto"` leaves a `"full" | number`.

feat:
- narrow a set of strings by a check (d09a05b)

test:
- cover checks on a set of strings (cdd8d93)
- reword first line of one-of-two test (46eb60c)

docs:
- say what a check leaves of a set of strings (0b953af)
- drop ruled-out strings from not built (dc8e201)

## v0.1.31

`console.log` writes a `%d` as it is, and the compiler now says so: a call
whose first of several arguments is text with a `%s`, `%d` or the like, or
a `%%`, is rejected with the name `format-in-log` and told to use `${}`.
Before, such a call compiled and printed other text than the same code
prints in Node.

feat:
- reject a %d format in console.log (e5a8276)

test:
- cover % in console.log (60608c0)

docs:
- say console.log writes a %d as it is (b3d88c7)

## v0.1.30

An object written after `===` or `!==` is now checked against the type of
the value before it when it has that value's fields. So `p === { x: 1, y:
2 }` compares two `Point` objects even when the fields of a `Point` are
sized integers, and a union of objects can be compared with one of its
objects written in place.

fix:
- check object after === as the other type (51a0b06)

test:
- cover object written after === (426f8a7)

docs:
- say how an object after === is typed (7c6aba5)

## v0.1.29

A loop can now give a variable its value and its checks. `let total:
number` set in the body of a `do` loop can be read after it, and so can
one set before each `break` of a `while (true)`. A value checked against
`null` on every way out of a loop is narrowed after the loop.

feat:
- follow every way out of a loop (be37d24)

test:
- cover values and checks carried out of loops (6d30d9e)

docs:
- say what holds after a loop (ad7b7f6)
- mark values given by loops built (70c3c11)

## v0.1.28

A check on an assignment now narrows the variable that was assigned. In
`while ((line = next()) !== null)`, `line` is a string inside the loop,
where before it had to be checked again.

feat:
- narrow by an assignment inside a condition (71c9bab)

test:
- cover checks on assignments (98052ec)

docs:
- let a check on an assignment narrow its variable (d2d6e99)
- mark narrowing by assignment in a condition built (6e498b7)

## v0.1.27

Two objects of a union can now be told apart by `true` and `false`, as in
`{ ok: true; text: string } | { ok: false; reason: string }`. `if
(result.ok)` then shows which object it is, the way a check on a `kind`
string does. A field typed `true` or `false` is a `boolean` that always
holds that value.

feat:
- fields typed true or false, and unions told apart by them (8953149)

test:
- cover true and false fields (f1af478)

docs:
- tell two objects of a union apart by true and false (eb1b541)
- mark unions told apart by a boolean built (fa6dcf3)

## v0.1.26

A union can now hold a set of strings beside other types, as in `type Size
= "auto" | number`. `size === "auto"` and `typeof` tell which it is, and a
`"auto" | number` goes where a union with more strings, or `string |
number`, is asked for.

feat:
- unions that hold a set of strings beside other types (c057d8f)

test:
- cover sets of strings inside unions (90aad2a)

docs:
- let a set of strings be one type of a union (5368c89)
- mark sets of strings in unions built (0cb03ec)

## v0.1.25

A field that every object of a union has with one type is now read and
assigned before any check: where each object of `Shape` has `id: number`,
`s.id` and `s.id += 1` work on a `Shape` as it is. Before, only the field
that tells the objects apart could be read there.

feat:
- read and assign a field shared by the objects of a union (aec9e56)

test:
- cover fields shared by the objects of a union (3f82ff5)

docs:
- let a field every object of a union has be used before a check (67446b7)
- mark shared union fields built (2c8d5b2)

## v0.1.24

`console.log` now prints objects. `console.log(user)` writes `{ name:
'ada', age: 36 }`, on one line while that is short and with a field on
each line when it is not, with the same text Node writes for the same
object. Fields are printed in the order the first type in the file lists
them.

feat:
- print objects with console.log (b8261a9)

test:
- cover printing objects (9092ad5)

docs:
- say how console.log writes an object (f18cce1)
- mark object printing built (81a8eb2)

## v0.1.23

A value that may be `null` now goes where a wider one is asked for: an
`i32?` becomes a `number?` or an `i64?` as an `i32` becomes a `number` or
an `i64`, and the two can be compared. Before, the value had to be checked
for `null` first.

feat:
- optional fits a wider optional (cb819b3)

test:
- optional fits a wider optional (e1c3eeb)

docs:
- a T? fits a wider U? (3adea19)

## v0.1.22

Three messages a review found inaccurate now say what is true: `<` on an
object names strings as well as numbers, and an assignment to `count!` or
to `user?.name` is refused with the fix to write, where the second was
called not built.

fix:
- say what < and assignment take (cfca254)

test:
- messages for < on objects and assignment through ! and ?. (e01ef23)

## v0.1.21

A `.` can follow a `?.` in one chain, as in `user?.address.city`: it reads
on only where there was a `user`, and the whole chain is `null` where
there was none. A field deep inside an object that may be missing is now
read in one expression.

feat:
- . after ?. in one chain (1c19e0a)

test:
- chains that stop at null (e2aefa5)

docs:
- a chain stops at the first null (7fa82ff)
- . after ?. built (464d813)

## v0.1.20

A function can now take an object or `null`, as in `function show(user:
User?)`, and is lent the caller's object like any other. An object kept
under a narrower type can be passed where a wider one is asked for: a
`User` to a `User?` parameter, a `Circle` to one that takes a `Shape`.
With this, one function can serve every object of a union and a missing
one too.

feat:
- parameters that take an object or null (e812118)

test:
- objects lent as a wider type (2845c5e)

docs:
- object lent as a wider type (bb0edf9)
- object-or-null parameters built (fb8cb65)

## v0.1.19

Three fixes from a review. A loop that changes a narrowed variable only
with operators such as `+=` and `++` keeps what a check showed, so a
counter that may be `null` can be checked once and then counted up. `if
(user)` is accepted where an earlier check already showed the object is
there. Passing an object with extra fields is now reported as not built,
where it was reported as a wrong type.

fix:
- keep narrowing through operators in loops (f997447)

test:
- narrowing kept by operators, object checked twice (394aa6b)

docs:
- checks kept by operators, object asked again (02829ee)
- extra fields not built (1951e0e)

## v0.1.18

`f32` is built, the last of the number types. Two `f32` values give an
`f32` with every arithmetic operator, an `f32` becomes a `number` when
mixed with one, and `as f32` rounds a `number` or an integer to the
nearest `f32`. A program can now keep and work on floats at half the size,
as audio samples and coordinates are.

feat:
- f32 (7739e2c)

test:
- f32 (a74ab8c)

docs:
- f32 rules (50ba0fc)
- f32 built (bb3c534)

## v0.1.17

A value that may be `null` is now narrowed by being equal to a value that
is never `null`, as in `if (count === 3)`, and by the cases of a `switch`:
after a `case null:` the `default` holds a value that is not `null`, and
so does the code after the `switch` when that case leaves. A `switch` can
now sort out `null` and go on with the plain value, with no second check.

feat:
- narrow by equality and by switch case (ecf8311)

test:
- narrowing by equality and by case (af0abc5)

docs:
- equality with a value narrows (e74ac88)
- case null narrows (96c818b)

## v0.1.16

`typeof` now takes a value that may be `null`, and gives `"object"` for
`null` as JavaScript does. A check such as `typeof id === "string"` on a
`string | number | null` shows that `id` is a string and not `null`, so
such a value can be told apart with `if` or `switch` without a separate
check for `null` first.

feat:
- typeof on a value that may be null (2bb8d2f)

test:
- typeof on a value that may be null (4679f12)

docs:
- typeof null is "object" (bcd97f4)
- typeof of value or null built (c9c9354)

## v0.1.15

`x ??= value` is built: it gives `x` the value only when `x` holds `null`,
and works the value out only then. After it `x` is narrowed, so a program
can fill in a missing value in one line and go on to use it as a plain
value.

feat:
- ??= on optional values (d1a427c)

test:
- ??= on optional values (68810b7)

docs:
- ??= gives a value when there is none (682a66f)
- ??= built (56c1b5a)

## v0.1.14

A `let` can be declared without a value when its type is written, as in
`let label: string;`, and given one later in an `if` or a `switch`. The
compiler follows every way to a read, and one that arrives without a value
is a compile error. After a `switch` whose cases all give a value, or all
narrow a variable, that now holds.

feat:
- let declared without a value (18a06cb)

test:
- let declared without a value (c7e1c79)

docs:
- let declared without a value (6e3eed0)
- let without a value built (59b128f)

## v0.1.13

Four faults found by review are fixed. A value could be read as not `null`
after an assignment that never ran, on the right of `||=` or `&&=`, or
after `user.tag!.note = null`, and the program crashed. A function that
changed the strings of an object made for the call left one freed twice
and one never freed. `??` between two named objects is now reported as not
built, as `? :` is.

fix:
- narrowing kept after a change it could not see (4154a32)
- release temporary object as the call left it (7bc5f4a)

test:
- narrowing and temporaries after hidden changes (cc13c47)

docs:
- ?? between named objects not built (5cafedf)

## v0.1.12

A union can hold objects that a field tells apart, such as a `Shape` that
is a circle or a square by its `kind`. Reading `s.kind` works at any time,
and `s.kind === "circle"` or a `case` of `switch (s.kind)` shows which
object it is, so its other fields can be read. A `switch` on `typeof` now
narrows in its cases too, and `default` takes whatever no case named.

feat:
- unions of objects told apart by a field (d901abc)

test:
- unions of objects (5519182)

docs:
- unions of objects told apart by a field (db7bc0b)
- unions of objects built (98fe82b)

## v0.1.11

A type can be a union of numbers, strings and booleans, such as `string |
number`. A value of either type fits it, `typeof` tells which one it
holds, and a check such as `typeof x === "string"` narrows the value in
both branches, as in TypeScript. Before a check a union can be compared,
printed and joined into a string. A union that holds an object is still to
come.

feat:
- unions of values, narrowed by typeof (2206768)

test:
- unions of values and typeof (f72a794)

docs:
- unions of values and typeof (33f2c5c)
- unions of values built (d19bec7)

## v0.1.10

A `const` at the top of a file now works: a number, a string, a boolean,
`null` or one of a fixed set of strings, written as a literal or worked
out with operators from the constants above it. Every function in the file
can read it, also the ones written above it. A constant made by a call,
one that holds an object and one that joins strings are still to come.

feat:
- module-level constants (61b3de1)

test:
- module-level constants (75b3bba)

docs:
- module-level constant takes no type from its uses (4bbf3a0)
- module-level constants built (e72f59b)

## v0.1.9

A type can be a fixed set of strings, such as `"asc" | "desc"`, where
unions were `not-built-yet` before. A value that is one of a few known
words can now be declared, passed, compared and printed, and is used as a
`string` wherever one is asked for. A `switch` on it must have a case for
each string or a `default`, so adding a string points out every place to
update. `T | null` can be written for `T?`.

feat:
- add types that are a fixed set of strings (877713c)

test:
- check sets of strings, `T | null` and switches that cover every value (286bbb2)

docs:
- say what a type made of string literals takes and gives (6822b65)
- list sets of strings as built (7f16e7d)

## v0.1.8

`switch` works, where it was `not-built-yet` before: on a number, a
string, a `boolean` or a value that may be `null`, with cases that run on
into the next, `break`, and a `default` anywhere. A program can now pick
one of several paths by a value without a chain of `if`s. Each case is a
block of its own, and two cases with the same literal are a compile error.

feat:
- add `switch` (fc31789)

test:
- check `switch`, its cases and what it frees (baffc06)

docs:
- say how `switch` picks a case and what a case holds (4726628)
- list `switch` as built (a1d29df)

## v0.1.7

Optional types work: a `T?` holds a value or `null`, where both were
`not-built-yet` before. A value that may be missing can now be declared,
passed, stored in a field, compared and printed, and is used through
`?.`, `??`, `!` or a check against `null`. After such a check the compiler
treats the value as a plain `T` until it might have changed, and using a
`T?` as a `T` without one is a compile error. A `T?` field or a last `T?`
parameter that is left out is `null`.

feat:
- add optional types, `null` and narrowing (9ce81b0)

test:
- check optional values and narrowing (cec0628)

docs:
- say how a `T?` is checked, compared and printed (67ff32e)
- list optional types as built (c2c965f)

## v0.1.6

Object types work: a `type` or `interface` with fields can be declared,
made with `{ x: 1, y: 2 }` or the short `{ x, y }`, read and written
through `.`, nested, passed to functions, returned and compared with
`===`, where all of it was `not-built-yet` before. A program can now keep
several values together under one name. An object is stored inline with no
allocation, and the strings in its fields are freed with it.

feat:
- add object types, their fields and `===` on them (ab0f218)
- take `{ x, y }` as fields named after their values (59f5dc2)

fix:
- lend the assigned variable, not a copy of its object (8ca16b2)

test:
- check objects, their fields and equality (b4c5583)
- check a field written as a name alone (eead4d8)
- check an assignment passed to a function (53e45f9)
- check how a message names an object type (460dd83)
- check an unused call that gives an object (a184054)

docs:
- say how object fields are read, written and typed (b6acfcd)
- list objects as built (f7563c4)
- say what a field written as a name alone means (5c37e13)
- take the short field form off the not-built list (bf3ca22)
- list `? :` between named objects as not built (b431865)

## v0.1.5

Two strings can be put in order: `<`, `>`, `<=` and `>=` compare them
character by character, where they were `not-built-yet` before. A program
can now sort names or check that a text lies in a range. The character
with the lower code point comes first, and a string that is the start of
another comes before it.

feat:
- say which of two strings comes first (ca8c304)
- compare strings with `<`, `>`, `<=` and `>=` (cff8e86)

fix:
- let the memory check see a freed string being ordered (dab9b28)

test:
- check the order of strings (19e3364)

docs:
- say how `<` orders two strings (2f5689c)
- take string order off the not-built list (c6bbde2)

## v0.1.4

Strings can be put together: `+` joins a string with a string, a number or
a `boolean`, `+=` joins onto a variable, and a template string holds
values in `${}`, where all three were `not-built-yet` before. A program can
now build the text it prints. A string made while the program runs is
freed when its last holder lets go, and the tests run every program with a
check that each string was freed once and never used after that.

feat:
- count who holds a string and join strings (9f9eac8)
- join strings with `+` and template strings (237f85d)

fix:
- free the string of an unused call to a function still being checked (b33daed)
- read line ends, pairs and digit escapes in a string (cba5f5e)
- let the memory check see a freed string being read (3a28b11)

test:
- check joined strings and run with the memory check (302b789)
- check string escapes, line ends and unused calls (81381e2)

docs:
- say what `+` joins and what a template string takes (334545d)
- list joined strings as built (f8bdd63)
- say how a string reads line ends, pairs and digit escapes (3826bca)

## v0.1.3

The bit operators work on the sized integers: `&`, `|`, `^`, `~`, `<<`,
`>>` and `>>>`, with their assignment forms, where they were
`not-built-yet` before. Flags, masks and hashes can now be written. A
`number` or an integer whose size was only inferred is refused with a
message that asks for a size, and a shift by the width of the type or more
stops the program.

feat:
- add the bit operators (9950cb0)

test:
- check the bit operators and shifts (bfdb16c)

docs:
- say what the bit operators take and give (eea14ba)

## v0.1.2

The sized integers work: `i8` to `u64`, `isize` and `usize` can be declared,
calculated with, compared, printed and converted with `as`, where they were
`not-built-yet` before. A whole-number literal takes the type its place
needs, a smaller integer becomes a larger one or a `number` by itself, and
`div` divides whole numbers. Arithmetic or an `as` whose answer does not
fit stops the program with a message that names the bug and the line, and
tests can now say where a program must stop.

feat:
- print integers and stop on a bug (03cfd1e)
- add the sized integer types (d1b555e)

fix:
- read `<` after `as T` as a comparison (a7a34ba)
- decide a literal's type only by an integer use (806adeb)

test:
- add a mark for where a program stops (5a1b0b2)
- check the integer rules and the bugs that stop a program (3722ee7)
- cover late-decided literals and `as` beside `<` (1a60d4b)

docs:
- say how the integer types work together (bcdada0)
- list the integer types as built (56ba1dc)
- say what decides a literal's type and how `as T <` reads (f046ed1)

## v0.1.1

Programs run. `jolt build` compiles one file to a native program through
LLVM, and `jolt run` builds and runs it, where `jolt check` could only say
whether the file was correct. It covers what the type checker handles:
numbers, booleans, string literals, functions, `if`, the loops and
`console.log`. Tests can now say what a program prints, and are built and
run to check it. Building `jolt` itself needs LLVM 18.1 and a C compiler.

feat:
- add the library programs are linked with (4eca806)
- build and run programs through LLVM (2dd721a)

test:
- add a mark for what a program prints (6b2853f)
- build and run programs that say what they print (e402da3)

docs:
- say what a program prints (eaa2c57)
- say what jolt build and jolt run handle (08cbe21)

## v0.1.0

`jolt check` now finds mistakes in names and types, where it found only
syntax errors before: a name nothing declares, a value of the wrong type, a
number used as a condition, a call with the wrong arguments, a path with no
`return`. It handles `number`, `boolean`, `string` and functions, and says
`not-built-yet` at the exact place for everything else. This is the first
release of the core milestone; programs cannot be run yet.

feat:
- look up every name in a file (a3a195a)
- check numbers, booleans, strings and functions (a2beb1a)

test:
- split tests into pieces of code and whole programs (bc517c8)

docs:
- add names, variables, functions and operators (ac56163)
- say what jolt check handles (0d9e90c)

ci:
- tag release commits on main (e4eda50)

chore:
- put commit refs and a description in release notes (e0b8f22)

## v0.0.3

Jolt code is coloured in editors. A TextMate grammar and a VS Code
extension live in `editors/vscode`, and GitHub colours `.jolt` files as
TypeScript. This is the last part of the syntax milestone.

feat:
- add syntax highlighting: TextMate grammar and VS Code extension (87fa6aa)

## v0.0.2

The code samples in the documents are now tests. Every `ts` block in
`README.md` and `docs/` must be read by the parser and laid out by the
formatter, so the documents and the compiler cannot drift apart.

test:
- run every code sample in the docs (4b54ce8)

## v0.0.1

`jolt fmt` rewrites a file in the one standard layout, and
`jolt fmt --check` lists the files it would change. The formatter reads its
own output back, so it refuses a file rather than lose a comment or change
what the program means.

feat:
- add jolt fmt and jolt fmt --check (ec60822)

fix:
- word comment-not-kept for any position (08779fd)

refactor:
- record where fields, properties, enum members and cases are written (8b0cd65)

chore:
- make every piece of progress a release (4e7d0a3)

## v0.0.0

The first release. The `jolt` tool reads the grammar in the documents and
`jolt check` reports syntax errors, each with its name, its place in the
file and a fix where there is one.

feat:
- add lexer, parser and jolt check (a5049e5)

docs:
- record state of syntax work (d217614)
