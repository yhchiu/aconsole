"""Shared statistics and the only public result schema."""

import math
import re
import statistics

from artifacts import LINUX, NAMES, TARGET
from common import CASES, DESKTOP, DIGEST, RAM, ROLES, LabError, require, result

# Unit, minimum sample count, inclusive upper limit (CPU is strict).
RULES = {
    "private": ("MiB", 300, 80),
    "visible_private": ("MiB", 300, 80),
    "working_set": ("MiB", 300, None),
    "swap": ("MiB", 300, None),
    "cpu": ("%", 300, 0.5),
    "visible_cpu": ("%", 300, 0.5),
    "tab_delta": ("MiB", 60, 8),
    "menu": ("ms", 1000, 16.7),
    "echo": ("ms", 1000, 16.7),
    "after_menu": ("ms", 1000, 16.7),
    "background": ("ms", 1000, 16.7),
    "cycles": ("MiB", 10, 10),
    "steady": ("MiB", 1800, None),
    "rotate": ("MiB", 72 * 3600, None),
}


def finite(value):
    return type(value) in (float, int) and -1e12 < value < 1e12 and math.isfinite(value)


def summarize(values, stat="median"):
    require(values and all(map(finite, values)), "samples")
    if stat == "p95":
        return sorted(values)[(95 * len(values) - 1) // 100]
    if stat == "mean":
        return statistics.mean(values)
    require(stat == "median", "config")
    return statistics.median(values)


def cpu(seconds, elapsed):
    require(
        finite(seconds) and finite(elapsed) and elapsed > 0 and seconds >= 0, "samples"
    )
    return 100 * seconds / elapsed


def metric(name, n, value, eligible=True, start=None):
    unit, count, limit = RULES[name]
    require(type(n) is int and 0 <= n <= 1000000 and finite(value), "samples")
    out = dict(name=name, n=n, value=value, unit=unit, comparison="無法比較")
    if name in ("steady", "rotate"):
        require(finite(start) and start >= 0, "samples")
        out["start"] = start
        limit = start + max(10, start * 0.05)
    out["limit"] = limit
    out["eligible"] = eligible is True and n == count
    out["spec"] = "無法判定"
    if out["eligible"] and limit is not None:
        passed = value < limit if unit == "%" else value <= limit
        out["spec"] = "通過" if passed else "失敗"
    return out


def clean_metrics(items):
    require(type(items) is list and len(items) <= len(RULES), "samples")
    out = {}
    for m in items:
        name = m["name"]
        require(
            name in RULES and name not in out and m["unit"] == RULES[name][0], "samples"
        )
        out[name] = metric(
            name, m["n"], m["value"], m.get("eligible", False), m.get("start")
        )
    return list(out.values())


def environment(data):
    env = {}
    for k, options in {
        "system": ("windows", "linux"),
        "desktop": ("console", "rdp", "x11", "wayland"),
        "backend": ("Dx12", "Vulkan", "Gl", "Gdi", "X11", "unknown"),
        "device": ("Cpu", "DiscreteGpu", "IntegratedGpu", "VirtualGpu", "unknown"),
        "target": (TARGET, "x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu"),
    }.items():
        require(data.get(k) in options, "environment")
        env[k] = data[k]
    for k in ("width", "height", "scale", "vcpus", "memory_mib", "refresh", "os_build"):
        v = data.get(k)
        require(type(v) is int and 0 <= v <= 1000000, "environment")
        env[k] = v
    env["exclusive"] = data.get("exclusive") is True
    return env


def compare(row, baselines):
    # Compare only repeated runs of one reference artifact under identical conditions.
    if len(baselines) < 2 or not row.get("environment", {}).get("exclusive"):
        return
    if any(
        r.get("environment") != row["environment"]
        or r["case"] != row["case"]
        or r.get("build") != baselines[0].get("build")
        or r["cleanup"] != "done"
        for r in baselines
    ):
        return
    if not baselines[0].get("build"):
        return
    for m in row.get("metrics", []):
        previous = [
            next(
                (item for item in r.get("metrics", []) if item["name"] == m["name"]),
                None,
            )
            for r in baselines
        ]
        if not m["eligible"] or any(
            not p or not p["eligible"] or p["unit"] != m["unit"] or p["n"] != m["n"]
            for p in previous
        ):
            continue
        values = [p["value"] for p in previous]
        center = summarize(values)
        spread = max(values) - min(values)
        old = metric(m["name"], m["n"], center, start=previous[0].get("start"))
        m.update(baseline=center, spread=spread, baseline_spec=old["spec"])
        m["comparison"] = (
            "新增退化"
            if m["value"] > center + spread
            else "既有超標"
            if old["spec"] == "失敗"
            else "無退化"
        )
    labels = [m["comparison"] for m in row.get("metrics", [])]
    for label in ("新增退化", "無法比較", "既有超標", "無退化"):
        if label in labels:
            row["comparison"] = label
            return


def assessment(case, platform, metrics, segments=None, budgets=None):
    required = (
        {
            "private",
            "cpu",
            "visible_private",
            "visible_cpu",
            "tab_delta",
            "echo",
            "after_menu",
            "background",
            "menu",
            "cycles",
            "swap" if platform == "linux" else "working_set",
        }
        if case == "benchmark"
        else {case}
    )
    require({m["name"] for m in metrics} == required, "samples")
    if case in ("steady", "rotate"):
        from budgets import validate
        from drivers.series import shape

        m = metrics[0]
        within = validate(budgets, case, m["n"] != RULES[case][1])
        blocks, length, keep = shape(case, m["n"] != RULES[case][1])
        require(
            segments and len(segments) == blocks and m["n"] == blocks * length,
            "samples",
        )
        for i, segment in enumerate(segments, 1):
            require(
                segment["end"] == i * length
                and segment["n"] == keep
                and all(
                    type(segment[k]) is int and 0 < segment[k] <= 1000000
                    for k in ("threads", "handles")
                )
                and finite(segment["private"])
                and segment["private"] > 0,
                "samples",
            )
        if m["eligible"] and (
            not within
            or any(
                all(a[k] < b[k] for a, b in zip(segments, segments[1:]))
                for k in ("threads", "handles")
            )
        ):
            m["spec"] = "失敗"
    return (
        "samples"
        if not all(m["eligible"] for m in metrics)
        else "failed"
        if any(m["spec"] == "失敗" for m in metrics)
        else "ok"
    )


def cycle_samples(samples, cycles):
    n = cycles["n"]
    require(n in (1, 10) and len(samples) == n + 1, "samples")
    clean = []
    for i, batch in enumerate(samples):
        require(
            type(batch["index"]) is int
            and batch["index"] == i
            and finite(batch["private"])
            and batch["private"] > 0
            and all(
                type(batch[k]) is int and 0 < batch[k] <= 1000000
                for k in ("handles", "threads")
            ),
            "samples",
        )
        clean.append({k: batch[k] for k in ("index", "private", "handles", "threads")})
    delta = max(batch["private"] for batch in clean) - clean[0]["private"]
    require(math.isclose(cycles["value"], delta, abs_tol=1e-9), "samples")
    return clean


def idle_result(probe, env, metrics, editor):
    from probes import IDLE_PROBES

    require(probe in IDLE_PROBES and env.get("exclusive") is True, "samples")
    expected = {"private", "cpu", "echo"}
    expected.add("swap" if env["system"] == "linux" else "working_set")
    items = clean_metrics(metrics)
    require(
        {m["name"] for m in items} == expected
        and all(m["eligible"] and m["value"] >= 0 for m in items)
        and all(m["value"] > 0 for m in items if m["name"] == "private"),
        "samples",
    )
    if probe.startswith("settings"):
        # Sample counts, then MiB before opening and while the editor is visible.
        require(
            len(editor) == 7
            and all(finite(v) and v > 0 for v in editor)
            and editor[:2] == [10, 30]
            and max(editor[3:5]) <= editor[5] <= editor[6],
            "samples",
        )
    else:
        require(editor == [], "samples")
    return dict(metrics=items, editor=editor)


def public(raw):
    require(isinstance(raw, dict), "incomplete")
    case = raw.get("case")
    if case not in (*CASES, "controller", "prepare", "cleanup"):
        case = "controller"
    cleanup = raw.get("cleanup")
    row = result(
        case,
        LabError(raw.get("reason")).reason,
        cleanup if cleanup in ("done", "failed", "none") else "unknown",
    )
    if case in ROLES:
        row["roles"] = {r: RAM[r] for r in ROLES[case]}
    if case in ("steady", "rotate") and type(raw.get("licensed")) is bool:
        row["licensed"] = raw["licensed"]
    if "build" in raw:
        b = raw["build"]
        require(
            re.fullmatch("[a-f0-9]{40}", b["revision"])
            and b["target"] in (TARGET, LINUX),
            "artifact",
        )
        names = NAMES if b["target"] == TARGET else {"aconsole"}
        if case in ("benchmark", "steady", "rotate") and b["target"] == LINUX:
            row["roles"] = {"linux": RAM["linux"]}
        if case in ("benchmark", "steady", "rotate") and b["target"] == TARGET:
            row["roles"]["viewer"] = RAM["viewer"]
        row["build"] = dict(
            revision=b["revision"],
            target=b["target"],
            sha256={
                k: b["sha256"][k]
                for k in sorted(names)
                if DIGEST.fullmatch(b["sha256"][k])
            },
        )
        require(len(row["build"]["sha256"]) == len(names), "artifact")
    if raw.get("version") in ("repeat", "reference", "candidate", "single"):
        row["version"] = raw["version"]
    if "rebuild" in raw:
        from probes import clean_rebuild

        require(
            case == "benchmark"
            and row["reason"] == "samples"
            and "metrics" not in raw
            and raw.get("environment", {}).get("exclusive") is True,
            "samples",
        )
        row["rebuild"] = clean_rebuild(raw["rebuild"])
    if "reclaim" in raw:
        from probes import clean_reclaim

        require(
            case == "benchmark"
            and row["reason"] == "samples"
            and "metrics" not in raw
            and raw.get("environment", {}).get("exclusive") is True,
            "samples",
        )
        row["probe"] = raw.get("probe")
        row["reclaim"] = clean_reclaim(raw["reclaim"], row["probe"])
    if "cost" in raw:
        from probes import clean_cost

        require(
            case == "benchmark"
            and row["reason"] == "samples"
            and "metrics" not in raw
            and raw.get("environment", {}).get("exclusive") is True,
            "samples",
        )
        row["cost"] = clean_cost(raw["cost"])
    if "menu_cycles" in raw:
        from probes import clean_cycles

        require(
            case == "benchmark"
            and row["reason"] == "samples"
            and not {
                "metrics",
                "menus",
                "startup",
                "footprint",
                "background",
                "timing",
            }.intersection(raw)
            and raw.get("environment", {}).get("exclusive") is True,
            "samples",
        )
        row["menu_cycles"] = clean_cycles(raw["menu_cycles"])
    if "menus" in raw:
        from probes import clean_menus

        require(
            case == "benchmark"
            and row["reason"] == "samples"
            and not {
                "metrics",
                "startup",
                "footprint",
                "background",
                "timing",
            }.intersection(raw),
            "samples",
        )
        row["probe"] = raw.get("probe")
        row["menus"] = clean_menus(raw["menus"], row["probe"])
    if "startup" in raw:
        from probes import clean_startup

        require(
            case == "benchmark"
            and row["reason"] == "samples"
            and not {"metrics", "footprint", "background", "timing"}.intersection(raw),
            "samples",
        )
        row["startup"] = clean_startup(raw["startup"])
    if "footprint" in raw:
        from probes import clean_footprint

        require(
            case == "benchmark"
            and row["reason"] == "samples"
            and not {"metrics", "background", "timing"}.intersection(raw),
            "samples",
        )
        row["footprint"] = clean_footprint(raw["footprint"])
    if "timing" in raw:
        from probes import TIMING, clean_timing

        require(
            case == "benchmark"
            and "metrics" not in raw
            and row["reason"] == "samples"
            and raw.get("probe") in TIMING,
            "samples",
        )
        row["probe"] = raw["probe"]
        row["timing"] = clean_timing(raw["timing"])
    if "background" in raw:
        from probes import clean_background

        require(
            case == "benchmark" and "metrics" not in raw and row["reason"] == "samples",
            "samples",
        )
        row["background"] = clean_background(raw["background"])
    if "cross" in raw:
        checks = raw["cross"]
        keys = ("private", "independent", "cpu", "independent_cpu")
        require(
            case == "benchmark"
            and [v["phase"] for v in checks] == ["off", "on", "closed"]
            and all(finite(v[k]) and v[k] >= 0 for v in checks for k in keys),
            "samples",
        )
        row["cross"] = [{k: v[k] for k in ("phase", *keys)} for v in checks]
    if "environment" in raw:
        row["environment"] = environment(raw["environment"])
        if row["environment"]["desktop"] == "console" and case == "benchmark":
            row["roles"].pop("viewer", None)
    if "idle" in raw:
        require(
            case == "benchmark"
            and row["reason"] == "samples"
            and "environment" in row
            and "metrics" not in raw,
            "samples",
        )
        row["probe"] = raw.get("probe")
        row["idle"] = idle_result(
            row["probe"],
            row["environment"],
            raw["idle"]["metrics"],
            raw["idle"]["editor"],
        )
    if "metrics" in raw:
        row["metrics"] = clean_metrics(raw["metrics"])
    if case in ("benchmark", "steady", "rotate") and (
        row["reason"] == "ok" or "metrics" in row
    ):
        require("environment" in row and "metrics" in row, "samples")
        env = row["environment"]
        if not env["exclusive"]:
            for m in row["metrics"]:
                m.update(eligible=False, spec="無法判定")
        if "segments" in raw:
            require(
                case in ("steady", "rotate") and len(raw["segments"]) <= 72, "samples"
            )
            row["segments"] = [
                {k: b[k] for k in ("end", "n", "private", "handles", "threads")}
                for b in raw["segments"]
            ]
        if case in ("steady", "rotate"):
            row["budgets"] = raw.get("budgets")
        reason = assessment(
            case, env["system"], row["metrics"], row.get("segments"), row.get("budgets")
        )
        if row["reason"] in ("ok", "failed", "samples"):
            row.update(result(case, reason, row["cleanup"]))
    if "viewer_exit" in raw:
        code = raw["viewer_exit"]
        require(
            case in ("benchmark", "steady", "rotate")
            and type(code) is int
            and -127 <= code <= 255,
            "samples",
        )
        row["viewer_exit"] = code
        if raw.get("viewer_status") in (
            "idle",
            "logon",
            "server",
            "logoff",
            "replaced",
            "denied",
            "shutdown",
            "graphics",
            "transport",
            "read",
            "write",
            "other",
            "unknown",
        ):
            row["viewer_status"] = raw["viewer_status"]
    if case == "benchmark" and raw.get("foreground") in (
        "exited",
        "none",
        "self",
        "desktop",
        "console",
        "activation",
        "other",
    ):
        row["foreground"] = raw["foreground"]
    if case == "benchmark" and "failure" in raw:
        step, position, source = raw["failure"]
        require(
            step
            in (
                "echo",
                "after_menu",
                "background",
                "menu",
                "tabs",
                "cycles",
                "outputs",
                "idle",
                "slow",
                "full",
                "minimized",
                "parse",
                "static",
                "short",
                "panel",
                "bar",
                "terminal",
                "tab",
                "profile",
                "control",
                "after_idle",
            )
            and type(position) is int
            and 0 <= position <= 1000
            and type(source) is int
            and 0 < source < 1000,
            "samples",
        )
        row["failure"] = [step, position, source]
    if case == "benchmark" and raw.get("stage") in (
        "boot",
        *RULES,
        *(f"batch{i}" for i in range(11)),
    ):
        row["stage"] = raw["stage"]
    if case in ("steady", "rotate") and raw.get("stage") in (
        "boot",
        "warmup",
        "saturated",
        *(f"block{i}" for i in range(1, 7 if case == "steady" else 73)),
    ):
        row["stage"] = raw["stage"]
    if case == "benchmark" and "metrics" in row and "batches" in raw:
        cycles = next(m for m in row["metrics"] if m["name"] == "cycles")
        row["batches"] = cycle_samples(raw.get("batches", []), cycles)
    if case == "rdp" and raw.get("stage") in (
        "boot",
        "running",
        "first",
        "disconnect",
        "mstsc",
        "reconnect",
        "collect",
    ):
        row["stage"] = raw["stage"]
    if case == "desktop" and raw.get("stage") in DESKTOP:
        row["stage"] = raw["stage"]
    if "grids" in raw:
        grids = raw["grids"]
        require(
            case == "rdp"
            and len(grids) == 3
            and all(
                len(g) == 2 and all(type(v) is int and 0 < v < 1000 for v in g)
                for g in grids
            ),
            "environment",
        )
        row["grids"] = grids
    return row


def render(rows):
    md = ["|案例|規格|基準比較|原因|清理|", "|---|---|---|---|---|"]
    md.extend(
        "|"
        + "|".join(r[k] for k in ("case", "spec", "comparison", "reason", "cleanup"))
        + "|"
        for r in rows
    )
    for r in rows:
        md.extend(["", "## " + r["case"] + " " + r.get("version", ""), ""])
        if "build" in r:
            b = r["build"]
            md.append(
                f"{b['target']} · {b['revision']} · SHA-256 {b['sha256'].get('aconsole.exe', b['sha256'].get('aconsole'))}"
            )
        if "roles" in r:
            md.append(" · ".join(f"{k} {v} MiB" for k, v in r["roles"].items()))
        if "licensed" in r:
            md.append(
                "Windows 授權啟用狀態 " + ("已確認" if r["licensed"] else "未確認")
            )
        if "stage" in r:
            md.append("最後階段 " + r["stage"])
        if "viewer_exit" in r:
            md.append(f"檢視端結束碼 {r['viewer_exit']} " + r.get("viewer_status", ""))
        if "foreground" in r:
            md.append(f"前景分類 {r['foreground']}")
        if "failure" in r:
            step, position, source = r["failure"]
            md.append(f"中止於 {step} 第 {position} 次，腳本第 {source} 行")
        if "grids" in r:
            md.append(" → ".join(f"{x}×{y}" for x, y in r["grids"]))
        if "environment" in r:
            md.append(" · ".join(f"{k}={v}" for k, v in r["environment"].items()))
        if "idle" in r:
            md.append(f"單項量測 {r['probe']}，未涵蓋整套 benchmark。")
            editor = r["idle"]["editor"]
            if editor:
                md.extend(
                    [
                        "",
                        "|開啟前 MiB|開啟時終端 MiB|設定 MiB|合計中位 MiB|合計觀測峰值 MiB|",
                        "|---:|---:|---:|---:|---:|",
                        "|" + "|".join(f"{v:.3f}" for v in editor[2:]) + "|",
                    ]
                )
            md.extend(["", "|測項|筆數|數值|判定|", "|---|---:|---:|---|"])
            for m in r["idle"]["metrics"]:
                md.append(
                    f"|{m['name']}|{m['n']}|{m['value']:.3f} {m['unit']}|{m['spec']}|"
                )
        if "rebuild" in r:
            md.extend(
                [
                    "",
                    "",
                    "|組別|次|舊回呼|重試|PTY|視窗強參照|裝置報告|配置|裝置 B|堆已用 B|堆提交 B|保留欄|私有 KiB|私有執行 KiB|工作集 KiB|HANDLE|執行緒|",
                    "|" + "---|" * 17,
                ]
            )
            md.extend("|" + "|".join(map(str, s)) + "|" for s in r["rebuild"])
        if "reclaim" in r:
            md.extend(
                [
                    "",
                    r["probe"],
                    "",
                    "|批|完成|配置數|配置 B|PTY|字形 B|歷史 B|預設堆已用 B|提交 B|樣本|私有 KiB|工作集 KiB|HANDLE|執行緒|子行程|",
                    "|" + "---|" * 15,
                ]
            )
            md.extend("|" + "|".join(map(str, s)) + "|" for s in r["reclaim"])
        if "cost" in r:
            from probes import cost_summary

            md.extend(
                [
                    "",
                    "|組別|產生|解析|幀|喚醒|CPU %|CPU 秒／千行|輸出峰值 B|回顯 P95 μs|",
                    "|" + "---|" * 9,
                ]
            )
            for sample in cost_summary(r["cost"]):
                md.append("|" + "|".join(map(str, sample)) + "|")
        if "menu_cycles" in r:
            md.extend(
                [
                    "",
                    "|選單|次數|P95 μs|回顯筆數|回顯 P95 μs|靜止多餘幀|",
                    "|" + "---|" * 6,
                ]
            )
            for sample in r["menu_cycles"]:
                md.append("|" + "|".join(map(str, sample[:6])) + "|")
            md.extend(
                [
                    "",
                    "|選單|次數|字形 B|私有 KiB|HANDLE 或 FD|執行緒|",
                    "|" + "---|" * 6,
                ]
            )
            for sample in r["menu_cycles"]:
                for point in sample[6]:
                    md.append("|" + sample[0] + "|" + "|".join(map(str, point)) + "|")
        if "menus" in r:
            idle = r["probe"] == "menu-idle"
            header = "|組別|欄|列|寬|高|畫面 B|字形 B|"
            header += (
                "秒|私有 KiB|CPU 萬分之一 %|Swap KiB|"
                if idle
                else "開啟字形 B|首次 μs|第二次 μs|百次 P95 μs|靜止多餘幀|"
            )
            md.extend(["", header, "|" + "---|" * (header.count("|") - 1)])
            for sample in r["menus"]:
                md.append("|" + "|".join(map(str, sample)) + "|")
        if "startup" in r:
            md.extend(
                [
                    "",
                    "|組別|後端|首幀 μs|私有 KiB|分頁峰值 KiB|縮放後 KiB|復原後 KiB|",
                    "|" + "---|" * 7,
                ]
            )
            for sample in r["startup"]:
                md.append("|" + "|".join(map(str, sample)) + "|")
        if "footprint" in r:
            md.extend(
                [
                    "",
                    "|組別|階段|畫面 B|字形 B|裝置|PTY|保留 KiB|提交 KiB|私有駐留 KiB|GDI|USER|私有 KiB|工作集 KiB|HANDLE|執行緒|",
                    "|" + "---|" * 15,
                ]
            )
            for sample in r["footprint"]:
                md.append("|" + "|".join(map(str, sample)) + "|")
        if "timing" in r:
            md.extend(
                [
                    "",
                    r["probe"],
                    "",
                    "|組別|序號|P95 μs|派送|入列|寫完|可讀|消費|解析|請求|繪字前|繪字後|取得及上傳|喚醒|幀|寫峰|讀峰|超標|≥100ms|經過 ms|程式|取樣器|宿主|前景|其他|私有 KiB|HANDLE|讀回超標|取得及上傳超標|取得及上傳≥100ms|提交≥100ms|",
                    "|" + "---|" * 31,
                ]
            )
            for sample in r["timing"]:
                md.append("|" + "|".join(map(str, sample)) + "|")
        if "background" in r:
            md.extend(
                [
                    "",
                    "|診斷|速率檢查|前五筆最大 μs|100 筆 P95 μs|每秒最少行|每秒最多行|",
                    "|---|---|---|---|---|---|",
                ]
            )
            for sample in r["background"]:
                md.append("|" + "|".join(map(str, sample)) + "|")
        if "cross" in r:
            md += [
                "",
                "|診斷面板|私有 MiB|獨立 MiB|CPU %|獨立 CPU %|",
                "|---|---|---|---|---|",
            ]
            for sample in r["cross"]:
                md.append("|" + "|".join(map(str, sample.values())) + "|")
        if not r.get("metrics"):
            continue
        md += [
            "",
            "|項目|筆數|單位|門檻|基準|基準規格|實測|規格|比較|",
            "|---|---|---|---|---|---|---|---|---|",
        ]
        for m in r["metrics"]:
            md.append(
                "|"
                + "|".join(
                    str(m[k]) if m.get(k) is not None else "—"
                    for k in (
                        "name",
                        "n",
                        "unit",
                        "limit",
                        "baseline",
                        "baseline_spec",
                        "value",
                        "spec",
                        "comparison",
                    )
                )
                + "|"
            )
        if "batches" in r:
            md.extend(
                [
                    "",
                    "|批次（0 為基準）|私有 MiB|控制代碼或 FD|執行緒|",
                    "|---|---|---|---|",
                ]
            )
            for batch in r["batches"]:
                md.append("|" + "|".join(map(str, batch.values())) + "|")
        if "budgets" in r:
            from budgets import describe

            values, pipes = describe(r["budgets"])
            md.extend(
                [
                    "",
                    "內部預算（容量單位 bytes）",
                    " · ".join(f"{k}={v}" for k, v in values.items()),
                    "",
                    "|頁|讀取峰值|寫入峰值|",
                    "|---|---|---|",
                ]
            )
            for i, (read, write) in enumerate(pipes, 1):
                md.append(f"|{i}|{read}|{write}|")
        if "segments" in r:
            md.extend(
                [
                    "",
                    "|結束秒|比較樣本|私有 MiB|控制代碼或 FD|執行緒|",
                    "|---|---|---|---|---|",
                ]
            )
            for segment in r["segments"]:
                md.append("|" + "|".join(str(v) for v in segment.values()) + "|")
    return "\n".join(md) + "\n"
