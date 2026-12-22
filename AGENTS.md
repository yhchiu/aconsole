# Keep aconsole lightweight

## Design for long sessions

- Reuse existing libraries. Justify new dependencies and persistent workers with measurements.
- Wait for events. Add polling or timers only when events cannot meet the need.
- Process background output in order. Merge redraw requests and paint only visible changes.
- Share resources across tabs. Set limits and test eviction for caches and scrollback.
- Bound PTY queues. Apply backpressure before they overflow.
- Load rarely used features on demand. Release their resources on close.
- Keep settings in a separate process. Preserve the terminal's rendering backend.

## Keep the performance limits

- For one idle tab, keep median private memory ≤ 80 MiB and average CPU below 0.5% of one logical core.
- Limit growth from 1 to 10 idle tabs to ≤ 8 MiB per added tab on average.
- After each of 10 batches of 100 tab open/close cycles, stay ≤ 10 MiB above the same baseline.
- Keep P95 menu opening and local echo ≤ 16.7 ms. Retest echo after menus and with 9 busy background tabs.
- For sampling rules and long runs, read section 4 of `docs/plans/20261215_aconsole/acceptance.md`.

## Compare against two baselines

- Compare release builds on the same platform, backend, and workload. Repeat the baseline to measure noise. Keep the original limits and workloads.
- For a performance-sensitive change, compare the affected paths with the revision immediately before the change.
- At each milestone and before release, also compare against the last stable release to catch cumulative regressions. Keep this reference fixed until the next stable release ships.
- Record the revisions and any missing comparisons. When a benchmark flags a regression, check its repeatability, absolute impact, and likely cause before expanding the scope of a fix.

## Triage performance regressions

- **Critical** — Fix leaks, unbounded growth, busy polling, and failures to release resources immediately. Block merging until resolved.
- **Major** — Fix new limit violations and significant, reproducible regressions caused by the change before merging. Get user approval for any unavoidable exception.
- **Minor** — For small, reproducible regressions within budget, record the measurements and track a follow-up. Review them together at the next milestone and escalate if their cumulative impact is significant.
- **Unconfirmed** — Record noise, isolated outliers, and differences with no established link to the change. Avoid unrelated optimizations or repeated full runs to clear an alert.

## Match checks to the change

- Before each commit, run the checks relevant to the changed files and behavior.
- For Rust changes, run `sh tools/build.sh check` for formatting, Clippy, and tests.
- Build with `sh tools/build.sh release` for Linux or `sh tools/build.sh windows` for Windows.
- For VM tooling changes, run `sh tools/vm/test.sh`.
- For dependencies or background work, compare startup time, idle CPU, and memory before and after.
- Measure rarely used features before, during, and after use in the same session.
- Sample related processes together. Report each process and the peak of the summed samples.
- During development, run targeted benchmarks on affected platforms for rendering, event loop, PTY, and tab lifecycle changes. Expand coverage when evidence points to wider impact.
- At each milestone and before every stable release, run the full benchmark on Linux and Windows. Review outstanding regressions against both baselines.
- Before every stable release and for architectural changes, run the long-term stability tests in section 4.

## Verify visible changes and interactions

- Follow [the testing guide](docs/testing.md) for changes to appearance or interaction. Exercise the affected path in the running application on each affected desktop. Use an isolated display and synthetic data.
- Inspect the rendered result on screen, in a fresh capture, or through pixel readback. Check the effect of the same action independently through focus, clipboard contents, PTY input, saved settings, or another observable result. Include cancellation and relevant boundary cases.
- Record the build, environment, steps, expected and observed results, and evidence for each check in the plan's `verification.md`. Mark untested platforms and inconclusive checks explicitly. A build, unit test, or internal state check alone cannot establish desktop acceptance.
- Update the affected behavior spec and acceptance cases when the intended behavior changes. Keep raw captures and logs outside Git.

## Run benchmarks safely

- Use only authorized hosts. Point `$LAB` to a config outside the repository. Keep base images read-only.
- Run one workload at a time. Set `exclusive = true` and discard runs with competing load.
- Use 120×40 cells, 14-point text, 100% scaling, and a steady cursor for acceptance tests.
- For the full benchmark, run `python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform linux`. Repeat with `--platform windows`.
- Use `--quick` only for diagnosis. Restart interrupted runs from scratch.
- Clean up only resources verified to belong to the current run. Read `tools/vm/README.md` for recovery.
- Record results and skipped checks in the plan's `verification.md`. Separate known failures from new ones.
- Keep secrets, host identifiers, and raw logs out of Git. Commit anonymized measurements.
