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

**Built and tested (44 tests passing on one Linux machine):** `initialize`, `record`, `record_skew`, `record_signoff`, `query`, `correlate`, `audit`, `verify_chain`, `create_checkpoint`, `export_bundle`, `verify_bundle`, and `show_schema`. Hash-chained, content-addressed records, signed checkpoints (Ed25519), the Audit Completeness Gate with waivers, backfill tagging, 17 published JSON schemas, JSON/CSV/DOT/SARIF output, neutral JSON / Evidently JSON / TensorFlow Data Validation text readers, and a 12-case byte-exact conformance suite.

**NOT BUILT in 0.1.0:** the REST `serve` command and role-based access, the PostgreSQL adapter, all object-store adapters (`gs://`, `s3://`, `abfss://`), `publish_views` and the warehouse views, the OpenLineage and dbt readers, the Google/Amazon/Azure secret providers, structured logs and metrics, and the thin libraries for Python, Java, JavaScript or TypeScript, Go, and C Sharp.

**Compatibility matrix:** local directory is tested on one Linux machine; PostgreSQL is not built; Google Cloud Platform, Amazon Web Services, and Microsoft Azure are all **not yet tested**. See [the Completion document](docs/6_Completion_v2.txt) for the full, honest status.

## Build and use

```bash
cargo build --release          # one program file: target/release/feature_lineage_skew_ledger
cargo test                     # 44 tests, including the conformance replay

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

Exit codes: `0` success, `1` a finding or failed gate, `2` input or configuration error, `3` storage error or unreadable location, `4` internal error. Signing keys are given only as secret references such as `secret:environment:NAME` or `secret:file:PATH`. The location of the ledger can also come from `FEATURE_LINEAGE_SKEW_LEDGER_LOCATION`.

## Changelog

- **0.1.0** - first build: core library, command-line program, local-directory store, schemas, conformance suite. See the Refinement and Completion documents for decisions and limits.

## The documents

| Document | What it holds |
|---|---|
| [Definition](docs/1_Definition_v1.txt) | what the tool is, what it is not, and why it exists (the vision) |
| [Specification](docs/2_Specification_v1.txt) | the full product requirements |
| [Pseudocode](docs/3_Pseudocode_v1.txt) | every algorithm, written in English Readable Code |
| [Architecture](docs/4_Architecture_v1.txt) | the Rust design and the platform adapters |
| [Refinement](docs/5_Refinement_v2.txt) | what was measured, decided, and found by the tests |
| [Completion](docs/6_Completion_v2.txt) | the honest status report and compatibility matrix |
| [Demonstration](docs/7_Demonstration_v2.txt) | the real commands run and their results |
| [Announcing paper](paper/feature_lineage_skew_ledger_paper_v1.txt) | the scientific paper that announces version 0.1.0, with measured results and limits |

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
