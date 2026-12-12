# MaddyLab — Agent Rules

Project-specific rules for agents working in this repository. See `Tickets.md` for the
work breakdown and `PLAN.md` for the design input.

## Rust Build & Ticket Verification Rules
- **Fast Verification First:** After completing any ticket or modifying any `.rs` or `Cargo.toml` file, run `cargo check --workspace` (or `cargo check -p <crate_name>` for a single crate) instead of `cargo build` to validate types, borrow-checker rules, and dependencies quickly.
- **Full Build Only at Milestones:** Run `cargo build` only when specifically asked to produce an executable or verify final linking.
- **Dependency Hygiene:** When porting or adapting modules from `C:\Users\amade\bowerbird`, copy and reconcile all required crate dependencies and features in `Cargo.toml` before running `cargo check`. Do not leave unused imports or dead-code compiler warnings unresolved before marking a ticket complete.
- **Ticket Discipline:** Implement one ticket at a time from `Tickets.md`. Do not mark a ticket done until `cargo check` passes with zero errors, and update `.opencode/summary.md` (under 150 lines) after each completed ticket.
