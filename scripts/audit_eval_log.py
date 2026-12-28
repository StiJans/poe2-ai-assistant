#!/usr/bin/env python3
"""
Audit script for PoE2 AI Assistant `eval_log.jsonl`.

Groups item evaluations, craft progressions, live Trade lookups, AI verdicts,
and manual flags into per-item timelines, and highlights scoring/Trade/parser
anomalies automatically.
"""

from __future__ import annotations

import argparse
import io
import json
import os
import sys
from collections import Counter, defaultdict
from datetime import datetime
from pathlib import Path
from typing import Any


def default_log_path() -> Path:
    appdata = os.environ.get("APPDATA")
    if appdata:
        return Path(appdata) / "io.github.poe2-ai-assistant" / "eval_log.jsonl"
    home = Path.home()
    mac = home / "Library" / "Application Support" / "io.github.poe2-ai-assistant" / "eval_log.jsonl"
    if mac.exists():
        return mac
    return home / ".local" / "share" / "io.github.poe2-ai-assistant" / "eval_log.jsonl"


def parse_ts(raw: str | None) -> float:
    if not raw:
        return 0.0
    try:
        return datetime.fromisoformat(raw.replace("Z", "+00:00")).timestamp()
    except ValueError:
        return 0.0


def is_local_weapon_mod(text: str) -> bool:
    low = text.lower()
    return any(
        kw in low
        for kw in (
            "adds ",
            "добавляет ",
            "increased physical damage",
            "увеличение физического урона",
            "critical hit chance",
            "шанса критического",
            "attack speed",
            "скорости атаки",
        )
    )


def load_entries(path: Path, last_n: int | None = None) -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []
    with path.open("r", encoding="utf-8", errors="replace") as f:
        for idx, line in enumerate(f, 1):
            line = line.strip()
            if not line:
                continue
            try:
                obj = json.loads(line)
                obj["_line"] = idx
                obj["_ts"] = parse_ts(obj.get("ts"))
                rows.append(obj)
            except json.JSONDecodeError:
                continue
    if last_n and last_n > 0:
        rows = rows[-last_n:]
    return rows


def group_sessions(rows: list[dict[str, Any]]) -> list[dict[str, Any]]:
    """Groups eval/trade/ai/flag records for the same item within a 30-min window."""
    sessions: list[dict[str, Any]] = []

    def find_session(name: str, base_type: str, item_class: str, ts: float) -> dict[str, Any] | None:
        for s in reversed(sessions):
            if ts - s["last_ts"] > 1800:
                continue
            if name and s["name"] == name:
                return s
            # Magic -> Rare craft upgrade: base_type substring match
            if (
                base_type
                and s["base_type"]
                and s["item_class"] == item_class
                and (base_type in s["base_type"] or s["base_type"] in base_type)
                and ts - s["last_ts"] <= 300
            ):
                return s
        return None

    for row in rows:
        kind = row.get("kind", "unknown")
        ts = row["_ts"]
        if kind == "eval":
            it = row.get("item") or {}
            name = it.get("name") or ""
            base_type = it.get("base_type") or ""
            item_class = it.get("item_class") or ""
            sess = find_session(name, base_type, item_class, ts)
            if sess is None:
                sess = {
                    "name": name,
                    "base_type": base_type,
                    "item_class": item_class,
                    "rarity": it.get("rarity", ""),
                    "ilvl": it.get("item_level"),
                    "first_ts": ts,
                    "last_ts": ts,
                    "evals": [],
                    "trades": [],
                    "ais": [],
                    "flags": [],
                }
                sessions.append(sess)
            sess["last_ts"] = ts
            sess["name"] = name or sess["name"]
            sess["base_type"] = base_type or sess["base_type"]
            sess["rarity"] = it.get("rarity") or sess["rarity"]
            sess["evals"].append(row)
        elif kind == "trade":
            name = row.get("item_name") or ""
            item_class = row.get("item_class") or ""
            sess = find_session(name, "", item_class, ts)
            if sess is None:
                sess = {
                    "name": name,
                    "base_type": "",
                    "item_class": item_class,
                    "rarity": row.get("rarity", ""),
                    "ilvl": None,
                    "first_ts": ts,
                    "last_ts": ts,
                    "evals": [],
                    "trades": [],
                    "ais": [],
                    "flags": [],
                }
                sessions.append(sess)
            sess["last_ts"] = ts
            sess["trades"].append(row)
        elif kind == "ai":
            name = row.get("item_name") or ""
            item_class = row.get("item_class") or ""
            sess = find_session(name, "", item_class, ts)
            if sess is not None:
                sess["last_ts"] = ts
                sess["ais"].append(row)
        elif kind == "flag":
            name = row.get("item_name") or ""
            base_type = row.get("base_type") or ""
            item_class = row.get("item_class") or ""
            sess = find_session(name, base_type, item_class, ts)
            if sess is None:
                sess = {
                    "name": name,
                    "base_type": base_type,
                    "item_class": item_class,
                    "rarity": row.get("rarity", ""),
                    "ilvl": None,
                    "first_ts": ts,
                    "last_ts": ts,
                    "evals": [],
                    "trades": [],
                    "ais": [],
                    "flags": [],
                }
                sessions.append(sess)
            sess["last_ts"] = ts
            sess["flags"].append(row)

    return sessions


def analyze(rows: list[dict[str, Any]]) -> dict[str, Any]:
    sessions = group_sessions(rows)
    counts = Counter(r.get("kind", "unknown") for r in rows)

    overrated: list[dict[str, Any]] = []
    underrated: list[dict[str, Any]] = []
    unmatched_mods: list[dict[str, Any]] = []
    zero_samples: list[dict[str, Any]] = []
    zero_matches: list[dict[str, Any]] = []
    low_mod_rares: list[dict[str, Any]] = []
    craft_chains: list[dict[str, Any]] = []
    flagged_sessions: list[dict[str, Any]] = []
    by_class_stats: dict[str, list[tuple[int, float]]] = defaultdict(list)

    for s in sessions:
        if s["flags"]:
            flagged_sessions.append(s)

        # Deduplicate identical raw_clipboard checks within one session to detect real craft steps
        unique_steps: list[dict[str, Any]] = []
        seen_raw: set[str] = set()
        for ev in s["evals"]:
            raw = ev.get("raw_clipboard") or ""
            if raw and raw in seen_raw:
                continue
            if raw:
                seen_raw.add(raw)
            unique_steps.append(ev)

        if len(unique_steps) >= 2:
            craft_chains.append({"session": s, "steps": unique_steps})

        for ev in unique_steps:
            it = ev.get("item") or {}
            if (
                it.get("rarity") == "rare"
                and not it.get("unidentified")
                and len(it.get("mods") or []) < 2
            ):
                low_mod_rares.append({"session": s, "eval": ev})

        last_eval = unique_steps[-1] if unique_steps else None
        last_verdict = (last_eval or {}).get("verdict") or {}
        last_item = (last_eval or {}).get("item") or {}
        score = last_verdict.get("local_score")
        grade = last_verdict.get("score_grade")
        action = last_verdict.get("action")
        is_weapon = last_item.get("weapon_stats") is not None

        for tr in s["trades"]:
            sel = tr.get("selected_mods") or []
            matched = set(tr.get("matched_mods") or [])
            missing = [
                m
                for m in sel
                if m not in matched
                and not (is_weapon and is_local_weapon_mod(m))
            ]
            if missing and tr.get("rarity") not in ("Currency", "currency"):
                unmatched_mods.append(
                    {
                        "name": s["name"],
                        "class": s["item_class"],
                        "rarity": s["rarity"],
                        "missing": missing,
                        "total_matches": tr.get("total_matches", 0),
                        "ts": tr.get("ts"),
                    }
                )

            tot = tr.get("total_matches", 0) or 0
            samp = tr.get("sample_count", 0) or 0
            med = tr.get("median_exalted") or 0.0
            mn = tr.get("min_exalted") or 0.0

            if tot > 0 and samp == 0:
                zero_samples.append({"name": s["name"], "class": s["item_class"], "trade": tr})
            elif tot == 0 and len(sel) >= 1:
                zero_matches.append({"name": s["name"], "class": s["item_class"], "trade": tr})

            if score is not None and samp >= 3 and med > 0:
                by_class_stats[s["item_class"]].append((score, med))
                if score >= 68 and med <= 3.0 and tot >= 20:
                    overrated.append(
                        {
                            "name": s["name"],
                            "base": s["base_type"],
                            "class": s["item_class"],
                            "score": score,
                            "grade": grade,
                            "action": action,
                            "median_ex": med,
                            "min_ex": mn,
                            "total_matches": tot,
                            "selected_mods": sel,
                            "ts": tr.get("ts"),
                        }
                    )
                elif score < 48 and med >= 10.0 and tot >= 10:
                    underrated.append(
                        {
                            "name": s["name"],
                            "base": s["base_type"],
                            "class": s["item_class"],
                            "score": score,
                            "grade": grade,
                            "action": action,
                            "median_ex": med,
                            "min_ex": mn,
                            "total_matches": tot,
                            "selected_mods": sel,
                            "ts": tr.get("ts"),
                        }
                    )

    return {
        "counts": dict(counts),
        "total_sessions": len(sessions),
        "sessions": sessions,
        "flagged": flagged_sessions,
        "overrated": overrated,
        "underrated": underrated,
        "unmatched_mods": unmatched_mods,
        "zero_samples": zero_samples,
        "zero_matches": zero_matches,
        "low_mod_rares": low_mod_rares,
        "craft_chains": craft_chains,
        "by_class_stats": {k: v for k, v in by_class_stats.items()},
    }


def print_report(rep: dict[str, Any]) -> None:
    print("=" * 72)
    print("PoE2 AI Assistant — Eval Log Audit")
    print("=" * 72)
    print(f"Records: {rep['counts']} | Grouped item sessions: {rep['total_sessions']}")
    print(
        f"Summary: {len(rep['flagged'])} flagged | "
        f"{len(rep['overrated'])} overrated | "
        f"{len(rep['underrated'])} underrated | "
        f"{len(rep['unmatched_mods'])} unmatched-mod queries | "
        f"{len(rep['zero_samples'])} 0-sample fetches | "
        f"{len(rep['zero_matches'])} 0-match queries | "
        f"{len(rep['craft_chains'])} craft chains"
    )

    if rep["flagged"]:
        print("\n[1] FLAGGED BY USER")
        for s in rep["flagged"]:
            print(f"  * {s['name']} ({s['base_type']} | {s['item_class']}) — {len(s['flags'])} flag(s)")
            for fl in s["flags"]:
                print(f"    - {fl.get('verdict_action')} score={fl.get('score')} | {fl.get('price_info')} | {fl.get('summary')}")

    if rep["overrated"]:
        print("\n[2] OVERRATED (Local score >= 68, Trade median <= 3 ex on 20+ lots)")
        seen = set()
        for o in rep["overrated"]:
            key = (o["name"], o["score"], o["median_ex"])
            if key in seen:
                continue
            seen.add(key)
            print(
                f"  * {o['name']} ({o['base']} | {o['class']}): "
                f"Local Rank {o['grade']} ({o['score']}/100, {o['action']}) "
                f"vs Trade ~{o['median_ex']:.1f} ex (min {o['min_ex']:.1f}, {o['total_matches']} lots)"
            )
            if o["selected_mods"]:
                print(f"    filters: {', '.join(o['selected_mods'])}")

    if rep["underrated"]:
        print("\n[3] UNDERRATED (Local score < 48 TRASH, Trade median >= 10 ex on 10+ lots)")
        seen = set()
        for u in rep["underrated"]:
            key = (u["name"], u["score"], u["median_ex"])
            if key in seen:
                continue
            seen.add(key)
            print(
                f"  * {u['name']} ({u['base']} | {u['class']}): "
                f"Local Rank {u['grade']} ({u['score']}/100, {u['action']}) "
                f"vs Trade ~{u['median_ex']:.1f} ex (min {u['min_ex']:.1f}, {u['total_matches']} lots)"
            )
            if u["selected_mods"]:
                print(f"    filters: {', '.join(u['selected_mods'])}")

    if rep["unmatched_mods"]:
        print("\n[4] UNMATCHED TRADE MODS (selected_mods missing from Trade stat index)")
        agg = Counter()
        for u in rep["unmatched_mods"]:
            for m in u["missing"]:
                agg[(u["class"], m)] += 1
        for (cls, mod), cnt in agg.most_common(15):
            print(f"  * [{cnt}x] ({cls}) {mod}")

    if rep["zero_samples"]:
        print("\n[5] ZERO-SAMPLE FETCHES (total_matches > 0, sample_count == 0)")
        for z in rep["zero_samples"][-10:]:
            tr = z["trade"]
            print(
                f"  * {z['name']} ({z['class']}): total={tr.get('total_matches')} "
                f"selected={tr.get('selected_mods')} ts={tr.get('ts')}"
            )

    if rep["zero_matches"]:
        print("\n[6] ZERO-MATCH QUERIES (total_matches == 0 with >=1 selected mod)")
        for z in rep["zero_matches"][-10:]:
            tr = z["trade"]
            print(
                f"  * {z['name']} ({z['class']}): selected={tr.get('selected_mods')} "
                f"matched={tr.get('matched_mods')}"
            )

    if rep["low_mod_rares"]:
        print("\n[7] LOW-MOD RARES (<2 parsed mods)")
        for lm in rep["low_mod_rares"][-10:]:
            s = lm["session"]
            it = lm["eval"].get("item") or {}
            print(f"  * {s['name']} ({s['base_type']}): mods={len(it.get('mods') or [])}")

    if rep["craft_chains"]:
        print(f"\n[8] CRAFT CHAINS ({len(rep['craft_chains'])} items crafted across >=2 steps)")
        for ch in rep["craft_chains"][-12:]:
            s = ch["session"]
            steps = ch["steps"]
            scores = []
            for st in steps:
                v = st.get("verdict") or {}
                it = st.get("item") or {}
                sc = v.get("local_score")
                op = it.get("open_prefixes")
                os_ = it.get("open_suffixes")
                slots = f"{op}P/{os_}S" if op is not None and os_ is not None else "?"
                diff = st.get("craft_diff") or {}
                diff_tag = f" [{diff.get('outcome')}]" if diff else ""
                scores.append(f"{sc}({slots}){diff_tag}")
            tr_note = ""
            if s["trades"]:
                last_tr = s["trades"][-1]
                tr_note = f" -> Trade ~{last_tr.get('median_exalted', 0):.1f} ex ({last_tr.get('total_matches', 0)} lots)"
            print(f"  * {s['name']} ({s['base_type']}): {' -> '.join(scores)}{tr_note}")

    if rep["by_class_stats"]:
        print("\n[9] SCORE vs TRADE MEDIAN BY ITEM CLASS (samples >= 3)")
        for cls, pairs in sorted(rep["by_class_stats"].items(), key=lambda kv: -len(kv[1])):
            avg_sc = sum(p[0] for p in pairs) / len(pairs)
            avg_med = sum(p[1] for p in pairs) / len(pairs)
            print(f"  * {cls}: n={len(pairs)}, avg_score={avg_sc:.1f}, avg_trade_median={avg_med:.1f} ex")


def inspect_item(sessions: list[dict[str, Any]], needle: str) -> None:
    q = needle.lower()
    hits = [
        s
        for s in sessions
        if q in (s["name"] or "").lower() or q in (s["base_type"] or "").lower()
    ]
    if not hits:
        print(f"No sessions matching '{needle}'.")
        return
    for s in hits:
        print("=" * 72)
        print(f"{s['name']} ({s['base_type']} | {s['item_class']} | ilvl {s['ilvl']})")
        print("=" * 72)
        for i, ev in enumerate(s["evals"], 1):
            v = ev.get("verdict") or {}
            it = ev.get("item") or {}
            diff = ev.get("craft_diff") or {}
            print(
                f"  [Eval #{i}] ts={ev.get('ts')} | Rank {v.get('score_grade')} "
                f"({v.get('local_score')}/100, {v.get('action')}) | "
                f"{it.get('open_prefixes')}P/{it.get('open_suffixes')}S"
            )
            if diff:
                print(f"    diff: {diff.get('outcome')} | {diff.get('summary_ru') or diff.get('summary_en')}")
            for m in it.get("mods") or []:
                tier = f"T{m['tier']} " if m.get("tier") else ""
                print(f"    - [{m.get('kind')}] {tier}{m.get('text')}")
        for i, tr in enumerate(s["trades"], 1):
            print(
                f"  [Trade #{i}] ~{tr.get('median_exalted', 0):.1f} ex "
                f"(min {tr.get('min_exalted', 0):.1f}, {tr.get('sample_count')}/{tr.get('total_matches')} lots, "
                f"status={tr.get('status_option')}, base_only={tr.get('this_base_only')})"
            )
            print(f"    selected: {tr.get('selected_mods')}")
            print(f"    matched:  {tr.get('matched_mods')}")
            if tr.get("base_filters"):
                print(f"    base_filters: {tr.get('base_filters')}")
        for i, ai in enumerate(s["ais"], 1):
            print(
                f"  [AI #{i}] {ai.get('model_used')} -> {ai.get('action')} | {ai.get('summary')}"
            )
        for i, fl in enumerate(s["flags"], 1):
            print(f"  [FLAG #{i}] {fl.get('verdict_action')} score={fl.get('score')} | {fl.get('summary')}")


def main() -> None:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    else:
        sys.stdout = io.TextIOWrapper(sys.stdout.buffer, encoding="utf-8", errors="replace")

    parser = argparse.ArgumentParser(description="Audit PoE2 AI Assistant eval_log.jsonl")
    parser.add_argument("--path", type=Path, default=default_log_path(), help="Path to eval_log.jsonl")
    parser.add_argument("--last", type=int, default=None, help="Only inspect last N log lines")
    parser.add_argument("--inspect", type=str, default=None, help="Dump full timeline for item name substring")
    parser.add_argument("--json", action="store_true", help="Print JSON summary")
    args = parser.parse_args()

    if not args.path.exists():
        print(f"Log file not found: {args.path}", file=sys.stderr)
        sys.exit(1)

    rows = load_entries(args.path, args.last)
    rep = analyze(rows)
    if args.inspect:
        inspect_item(rep["sessions"], args.inspect)
    elif args.json:
        rep_out = {k: v for k, v in rep.items() if k != "sessions"}
        print(json.dumps(rep_out, ensure_ascii=False, indent=2, default=str))
    else:
        print_report(rep)


if __name__ == "__main__":
    main()
