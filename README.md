<h1 align="center">Feature Lineage Skew Ledger</h1>

<p align="center">Founder: D. R. Dison (https://www.linkedin.com/in/d-r-dison)</p>

<p align="center">
  <img src="https://img.shields.io/badge/license-Apache--2.0-blue?style=for-the-badge" alt="license Apache--2.0">
  <img src="https://img.shields.io/badge/language-Rust-orange?style=for-the-badge" alt="language Rust">
  <img src="https://img.shields.io/badge/status-0.1.0%20built-green?style=for-the-badge" alt="status 0.1.0 built">
  <img src="https://img.shields.io/badge/version-0.1.0-blue?style=for-the-badge" alt="version 0.1.0">
</p>

<p align="center"><strong>An append-only, tamper-evident ledger of every machine learning feature version and every skew measurement, with signed model signoffs.</strong></p>

---

## What is Feature Lineage Skew Ledger?

> The Feature Lineage Skew Ledger is an append-only ledger (a record book in which new records are only ever added at the end and old records are never changed or removed) that keeps a tamper-evident history of every version of every machine learning feature, together with every measurement of skew (a difference between the data a model learned from and the data it sees once it is in use).

## Status: version 0.1.0 built, with parts not built

Version 0.1.0 is a working Rust library and command-line program with a local-directory ledger.

**Built and tested (72 tests passing in the default build and 97 with all features, on one Linux machine):** `initialize`, `record`, `record_skew`, `record_signoff`, `query`, `correlate`, `audit`, `verify_chain`, `create_checkpoint`, `export_bundle`, `verify_bundle`, and `show_schema`. Hash-chained, content-addressed records, signed checkpoints (Ed25519), the Audit Completeness Gate with waivers, backfill tagging, 17 published JSON schemas, JSON/CSV/DOT/SARIF output, neutral JSON / Evidently JSON / TensorFlow Data Validation text readers, and a 13-case byte-exact conformance suite. Optional cloud storage adapters for `gs://`, `s3://`, and `abfss://` locations are built behind three feature flags, and they are tested against a simulated store and against three free open source emulators on the same machine.

**NOT BUILT in 0.1.0:** the REST `serve` command and role-based access, the PostgreSQL adapter, any real-cloud test of the object-store adapters, the write-once checks of those adapters, `publish_views` and the warehouse views, the OpenLineage and dbt readers, the Google/Amazon/Azure secret providers, structured logs and metrics, and the thin libraries for Python, Java, JavaScript or TypeScript, Go, and C Sharp.

**Compatibility matrix:** local directory is tested on one Linux machine; PostgreSQL is not built; for each of Google Cloud Platform, Amazon Web Services, and Microsoft Azure the adapter is **built**, it is **tested against a simulated store and against a free open source emulator** (moto 5.2.7 for Amazon, fake-gcs-server 1.56.1 and Google's storage-testbench for Google, Azurite 3.38.0 for Azure), and the real-cloud tests were **not run**, so all three are **untested on the real cloud**. The Google write was tested against Google's storage-testbench (through a small local helper in the tests that repairs two of its limits; see below), and Azurite has the blob endpoint only. See [the Completion document](docs/6_Completion_v7.txt) for the full, honest status.

## Build and use

```bash
cargo build --release          # one program file: target/release/feature_lineage_skew_ledger
cargo test                     # 72 tests, including the conformance replay

L=/tmp/demo_ledger
B=target/release/feature_lineage_skew_ledger
cd conformance
../$B initialize --ledger $L --as-of 2026-12-23T09:00:00Z
../$B record --ledger $L --as-of 2026-12-23T10:00:00Z \
  --feature-manifest inputs/manifest_v1.json --stats inputs/statistics_neutral.json \
  --consumer-model-identifier churn_v4
../$B create_checkpoint --ledger $L --as-of 2026-12-23T11:00:00Z
../$B audit --ledger $L --model-identifier churn_v4 --require-signoff --format table   # exit 1: no signoff yet
../$B verify_chain --ledger $L                                                          # exit 0 when untouched
../$B show_schema ledger_entry
```

### Cloud locations (optional, off by default)

The default build has no cloud code and no cloud dependency. Three Cargo feature flags switch the adapters on:

All three flags switch on one shared base feature named `cloud_storage` (the only one that pulls in the optional cloud libraries); it was named `object_store_adapter` before version 0.1.0 was finished.

| Flag | Location form | Credentials come from |
|---|---|---|
| `google_cloud` | `gs://bucket/path` | the standard Google credential search (environment variables, credential file, attached service identity) |
| `amazon_web_services` | `s3://bucket/path` | the standard Amazon credential search (`AWS_` variables, shared files, attached role) |
| `microsoft_azure` | `abfss://container@account.dfs.core.windows.net/path` | the standard Azure credential search (`AZURE_` variables, attached identity) |

```bash
cargo build --release --features google_cloud          # or amazon_web_services, or microsoft_azure
cargo build --release --all-features                   # all three
cargo test --all-features                              # 97 tests, no account and no network needed (16 emulator tests skip with a note)
B=target/release/feature_lineage_skew_ledger
$B initialize --ledger gs://my-bucket/ledgers/main     # then every other command takes the same --ledger form
```

Rules: a trailing slash is ignored, an empty path means the bucket root, dotted segments (`..`), percent signs, backslashes, and empty segments are refused with exit code 3, and the short form `abfss://container/path` is refused. Without the matching flag, such a location exits 3 with the plain "not built" message, exactly as before. Errors name only the location and never print a secret. A ledger that requires write-once storage refuses to start on a cloud, because the write-once check is not built.

**Honest status of the cloud adapters:** built, tested against a simulated store (the `InMemory` store of the open source `object_store` crate), a hand-written fake, and three emulators, and **never run against a real cloud**.

### Running the emulator tests

The emulator tests are in `tests/emulator_storage.rs`. They skip with a printed note unless `EMULATOR_TESTS=1`, so `cargo test` stays hermetic. They talk only to `127.0.0.1`. Start the emulators yourself (the three in the table, plus Google's storage-testbench described below), then run:

```bash
EMULATOR_TESTS=1 cargo test --all-features             # 17 tests: 4 per emulator, 4 more for the Google write against storage-testbench, plus 1 that needs no emulator
```

| Platform | Emulator (version tested) | Licence (from its LICENSE file) | Where to get it | Address used |
|---|---|---|---|---|
| Amazon S3 | moto 5.2.7 | Apache-2.0 | `pip install "moto[server]"`, then `moto_server -p 5001` (https://github.com/getmoto/moto) | `http://127.0.0.1:5001` |
| Google Cloud Storage | fake-gcs-server 1.56.1 | BSD-style, two conditions | release download from https://github.com/fsouza/fake-gcs-server, run with `-scheme http -port 4443` | `http://127.0.0.1:4443` |
| Azure Blob Storage | Azurite 3.38.0 | MIT | `npm install azurite`, then `azurite-blob` (https://github.com/Azure/Azurite) | `http://127.0.0.1:10000` |

The tests set the platforms' own standard variables: `AWS_ENDPOINT_URL`, `AWS_ALLOW_HTTP`, dummy `AWS_` keys; `STORAGE_EMULATOR_HOST=127.0.0.1:4443` (the Google adapter reads it, skips the credential search, and never asks for a token); and `AZURE_STORAGE_USE_EMULATOR=true` (the public development account `devstoreaccount1`, so use `abfss://container@devstoreaccount1.dfs.core.windows.net/path`). Each test creates a container whose name starts with `feature-lineage-skew-ledger` and deletes it when it ends.

**Safety note for `STORAGE_EMULATOR_HOST`:** this setting is for local test emulators only. When it is set, the Google adapter skips the real credential search, sends an empty credential and allows plain http to whatever address it names. Never set it in production, in a shared environment, or with real data, and point it only at a local address such as `127.0.0.1`. When it is absent or blank, nothing changes.

Limits: fake-gcs-server 1.56.1 refuses the upload route the adapter writes with, so its tests seed objects through its JSON route and read them back through the adapter; Azurite has no dfs endpoint (the adapter uses the blob endpoint); none of the emulators checks credentials or access policy.

#### Google's storage-testbench (tests the adapter's real write)

Google's own storage-testbench (https://github.com/googleapis/storage-testbench, Apache-2.0, tested at commit 34353fb dated 2026-11-30) accepts the XML-style object upload that the adapter writes with. It is a Python program. To get and run it:

```bash
git clone https://github.com/googleapis/storage-testbench
cd storage-testbench
python3 -m venv .venv
.venv/bin/pip install -r requirements.txt     # the project's own requirements file
PATH="$PWD/.venv/bin:$PATH" python3 testbench_run.py 127.0.0.1 9000 10
```

The virtual environment's `bin` folder must be on `PATH` because `testbench_run.py` looks for `gunicorn` by name. The tests read the address from `GOOGLE_TESTBENCH_HOST` (default `127.0.0.1:9000`; it must be a local address) and skip with a printed note if nothing answers there. They create buckets named `feature-lineage-skew-ledger-testbench-...` through the JSON interface and delete them through the JSON interface.

What it proved: the adapter's create-only write by the XML-style upload, the loss of a second write to the same object (the testbench itself answers 412), byte-for-byte read-back through the adapter and through the JSON interface, the missing and oversized failure paths, and `initialize`, `record`, `create_checkpoint`, `verify_chain`, and `audit` on a `gs://` location giving the same output as a local folder.

Limits of the testbench, and what the tests do about them: its XML-style replies lack the `ETag` and `Last-Modified` headers that the `object_store` crate requires (real Google sends them), its XML-style list answers 404, its XML-style delete answers 405, and its large upload failed. The tests therefore reach it through a small helper inside `tests/emulator_storage.rs`, listening on `127.0.0.1` only, that forwards every request unchanged, adds the two missing headers, and answers the list from the testbench's JSON listing. A separate test goes straight to the testbench with no helper and prints the raw limits. The adapter's own delete and large upload are therefore **not tested**, and nothing here is a test of real Google.

Exit codes: `0` success, `1` a finding or failed gate, `2` input or configuration error, `3` storage error or unreadable location, `4` internal error. Signing keys are given only as secret references such as `secret:environment:NAME` or `secret:file:PATH`. The location of the ledger can also come from `FEATURE_LINEAGE_SKEW_LEDGER_LOCATION`.

## Changelog

- **0.1.0 plus repeated JSON key refusal** - every JSON input from outside the program, and every record read back from storage, now refuses an object that repeats a key (exit 2 for input files, exit 3 for stored records and bundle files) with the key, line, and column named; 19 new tests, no recorded output changed.
- **0.1.0 plus Google write tests** - the Google adapter's real write was tested against Google's storage-testbench (4 new tests, 77 in the all-features build, skipped unless `EMULATOR_TESTS=1`), through a small local helper that repairs two limits of that emulator. No defect of the adapter or the tool was found and no product code changed. Real-cloud tests were not run.
- **0.1.0 plus emulator tests** - the three cloud adapters were run against moto, fake-gcs-server, and Azurite (13 tests, skipped unless `EMULATOR_TESTS=1`). One defect was found and fixed: the Google adapter could not be pointed at an emulator and asked the cloud metadata address for a token, so it now honours `STORAGE_EMULATOR_HOST`. Real-cloud tests were not run.
- **0.1.0 plus cloud adapters** - added optional `google_cloud`, `amazon_web_services`, and `microsoft_azure` features: location parsing, an object-store ledger adapter, one small module per platform. The version number stays 0.1.0 because bumping it would change a conformance output (the SARIF tool version). Real-cloud tests were not run.
- **0.1.0** - first build: core library, command-line program, local-directory store, schemas, conformance suite. See the Refinement and Completion documents for decisions and limits.

## The documents

| Document | What it holds |
|---|---|
| [Definition](docs/1_Definition_v1.txt) | what the tool is, what it is not, and why it exists (the vision) |
| [Specification](docs/2_Specification_v2.txt) | the full product requirements |
| [Pseudocode](docs/3_Pseudocode_v1.txt) | every algorithm, written in English Readable Code |
| [Architecture](docs/4_Architecture_v3.txt) | the Rust design and the platform adapters |
| [Refinement](docs/5_Refinement_v7.txt) | what was measured, decided, and found by the tests |
| [Completion](docs/6_Completion_v7.txt) | the honest status report and compatibility matrix |
| [Demonstration](docs/7_Demonstration_v6.txt) | the real commands run and their results |
| [Announcing paper](paper/feature_lineage_skew_ledger_paper_v4.txt) | the scientific paper that announces version 0.1.0, its optional cloud adapters, and their emulator tests, with measured results and limits |

## How it is built

- **Portable.** Runs on open source software with no cloud account, and on Google Cloud Platform, Amazon Web Services, and Microsoft Azure, with the open source path first.
- **Reachable from any language.** One Rust core, a JSON command-line interface, JSON schemas, a REST interface, and thin official libraries for Python, Java, JavaScript or TypeScript, Go, and C Sharp.
- **Independent.** This tool stands alone, with no shared library between it and the other five tools of the family.
- **Readable.** Names are whole English words, and code carries English Readable Code comments with a Purpose clause on every function, block, and line.

## The rules this repository follows

Read [CONSTITUTION.md](CONSTITUTION.md) for the full text: The Portability Commandment, The Language Reach Commandment, The English Readable Code Commandment, The Documentation-First Commandment, The Names-Not-Numbers Commandment, The Scientific Paper Commandment, The Whole-Word Commandment, and the Ratified Decisions.

## License

Apache-2.0. See [LICENSE](LICENSE).

---

<p align="center">Part of the <strong>AIU</strong> (Artificial Intelligence University) family of open standards and tools.</p>
