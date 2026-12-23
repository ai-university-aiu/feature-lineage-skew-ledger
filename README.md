<h1 align="center">Feature Lineage Skew Ledger</h1>

<p align="center">Founder: D. R. Dison (https://www.linkedin.com/in/d-r-dison)</p>

<p align="center">
  <img src="https://img.shields.io/badge/license-Apache--2.0-blue?style=for-the-badge" alt="license Apache--2.0">
  <img src="https://img.shields.io/badge/language-Rust-orange?style=for-the-badge" alt="language Rust">
  <img src="https://img.shields.io/badge/status-documentation%20stage-yellow?style=for-the-badge" alt="status documentation%20stage">
  <img src="https://img.shields.io/badge/version-0.1.0%20planned-lightgrey?style=for-the-badge" alt="version 0.1.0%20planned">
</p>

<p align="center"><strong>An append-only, tamper-evident ledger of every machine learning feature version and every skew measurement, with signed model signoffs.</strong></p>

---

## What is Feature Lineage Skew Ledger?

> The Feature Lineage Skew Ledger is an append-only ledger (a record book in which new records are only ever added at the end and old records are never changed or removed) that keeps a tamper-evident history of every version of every machine learning feature, together with every measurement of skew (a difference between the data a model learned from and the data it sees once it is in use).

## Status: documentation first

This repository is at the **documentation stage**.

All seven documents of the DSPARCD method (Definition, Specification, Pseudocode, Architecture, Refinement, Completion, Demonstration) are written at version one.

**No code has been written yet, no tests have been run, and nothing has been measured.** The Completion document says so plainly.

The first release is planned as version 0.1.0, built in Rust.

## The documents

| Document | What it holds |
|---|---|
| [Definition](docs/1_Definition_v1.txt) | what the tool is, what it is not, and why it exists (the vision) |
| [Specification](docs/2_Specification_v1.txt) | the full product requirements |
| [Pseudocode](docs/3_Pseudocode_v1.txt) | every algorithm, written in English Readable Code |
| [Architecture](docs/4_Architecture_v1.txt) | the Rust design and the platform adapters |
| [Refinement](docs/5_Refinement_v1.txt) | the test plan, risks, and gate checklist |
| [Completion](docs/6_Completion_v1.txt) | the honest status report |
| [Demonstration](docs/7_Demonstration_v1.txt) | the plan for showing the tool to the world |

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
