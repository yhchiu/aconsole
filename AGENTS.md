# Keep aconsole lightweight

## Design for long sessions

- Reuse existing libraries. Justify new dependencies and persistent workers with measurements.
- Wait for events. Add polling or timers only when events cannot meet the need.
- Process background output in order. Merge redraw requests and paint only visible changes.
- Share resources across tabs. Set limits and test eviction for caches and scrollback.
- Bound PTY queues. Apply backpressure before they overflow.
- Load rarely used features on demand. Release their resources on close.
- Keep settings in a separate process. Preserve the terminal's rendering backend.

## Protect the baseline

- Compare release builds on the same platform, backend, and workload. Repeat the baseline to measure noise.
- Fix repeatable slowdowns or resource increases beyond that noise, even within budget.
- Get user approval for unavoidable regressions. Keep the original limits and workloads.
- For one idle tab, keep median private memory ≤ 80 MiB and average CPU below 0.5% of one logical core.
- Limit growth from 1 to 10 idle tabs to ≤ 8 MiB per added tab on average.
- After each of 10 batches of 100 tab open/close cycles, stay ≤ 10 MiB above the same baseline.
- Keep P95 menu opening and local echo ≤ 16.7 ms. Retest echo after menus and with 9 busy background tabs.
- For sampling rules and long runs, read section 4 of `docs/plans/20261215_aconsole/acceptance.md`.

## Match checks to the change

- For Rust changes, run `sh tools/build.sh check` for formatting, Clippy, and tests.
- Build with `sh tools/build.sh release` for Linux or `sh tools/build.sh windows` for Windows.
- For VM tooling changes, run `sh tools/vm/test.sh`.
- For dependencies or background work, compare startup time, idle CPU, and memory before and after.
- Measure rarely used features before, during, and after use in the same session.
- Sample related processes together. Report each process and the peak of the summed samples.
- For rendering, event loop, PTY, or tab lifecycle changes, run the full benchmark on both platforms.
- For major releases or architectural changes, run the long-term stability tests in section 4.

## Run benchmarks safely

- Use only authorized hosts. Point `$LAB` to a config outside the repository. Keep base images read-only.
- Run one workload at a time. Set `exclusive = true` and discard runs with competing load.
- Use 120×40 cells, 14-point text, 100% scaling, and a steady cursor for acceptance tests.
- Run `python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform linux`. Repeat with `--platform windows`.
- Use `--quick` only for diagnosis. Restart interrupted runs from scratch.
- Clean up only resources verified to belong to the current run. Read `tools/vm/README.md` for recovery.
- Record results and skipped checks in the plan's `verification.md`. Separate known failures from new ones.
- Keep secrets, host identifiers, and raw logs out of Git. Commit anonymized measurements.
