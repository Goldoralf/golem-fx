#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Build visuals/data/descriptors.json: every golem-fx pedal's complete, machine-readable descriptor.

golem builds its block sheet from it: the front panel (what the pedal face draws), then the expert
groups with their Custom switches. Sources, from the most to the least authoritative:

  code      data/manifest.json (`gfx-bench manifest`: id, name, kind, range, default, EXP) and each
            crate's src/plugin.rs (plugin name, VST3 class id, units, decimals, enum labels);
  hand      data/faces.json (the front panel) and data/groups.json (the expert groups);
  docs      the parameter tables of each crate's README.md / PARAMS.md / VOICING.md (display taper,
            one-line help, `depends:` notes, reference presets).

Every rule golem relies on is checked; the build fails on any violation:
  - every parameter is in the front panel or in exactly one group, and nothing else is;
  - ids and names are the plugin's; enum labels match the option count;
  - a group's `custom` is a bool parameter of that group; every `depends` names a real parameter.

It also writes visuals/data/ai-guide.json, golem.fm's patch-AI selection guide: each pedal's blocks and
preset count from the descriptors, plus the hand-curated data/ai.json (purpose, roles, position, pairs,
avoid, CPU, setup-only parameters, chain rules). The build fails if a bundled pedal has no ai.json entry,
if ai.json names an unknown crate, or if any id it cites is not a crate, a block type or (setup_only)
a parameter of that crate: a new pedal cannot ship without its guide entry.

    python3 visuals/tools/build-descriptors.py            # writes data/descriptors.json and data/ai-guide.json
    python3 visuals/tools/build-descriptors.py --check    # verifies both committed files are current
    python3 visuals/tools/build-descriptors.py --manifest # regenerates the manifest first (cargo)
"""
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "visuals" / "data"


def _load_build_data():
    import importlib.util
    spec = importlib.util.spec_from_file_location("build_data", Path(__file__).resolve().parent / "build-data.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


# ---------- code: plugin.rs ----------

def plugin_meta(crate: str) -> dict:
    text = (ROOT / crate / "src" / "plugin.rs").read_text()
    name = re.search(r'const NAME: &\'static str = "([^"]+)"', text).group(1)
    cid = re.search(r'const VST3_CLASS_ID: \[u8; 16\] = \*b"([^"]+)"', text).group(1)
    # struct field -> id
    fields = {m.group(2): m.group(1) for m in re.finditer(r'#\[id\s*=\s*"(\w+)"\]\s*(?:pub\s+)?(\w+)\s*:', text)}
    body = re.search(r"impl Default for \w+Params \{.*?Self \{(.*?)\n        \}\n    \}", text, re.S)
    units = {}
    if body:
        b = body.group(1)
        starts = [(m.start(), m.group(1)) for m in re.finditer(r"\n {12}(\w+):", b)]
        for k, (pos, field) in enumerate(starts):
            expr = b[pos:starts[k + 1][0] if k + 1 < len(starts) else len(b)]
            pid = fields.get(field, field)
            units[pid] = unit_of(expr)
    ints = {i: True for f, i in fields.items() if re.search(r"\b" + re.escape(f) + r"\s*:\s*IntParam\b", text)}
    return {"name": name, "class_id": cid, "units": units, "ints": ints}


GATE_HELPERS = {"db(": (" dB", 1), "ms(": (" ms", 1), "hz(": (" Hz", 0)}


def plugin_meters(crate: str, settable: set) -> list:
    """The read-only meters of one plugin: the `#[id]` fields of plugin.rs that the effect's PARAMS
    does not hold (golem reads them, never writes them; golem contract §Parameters)."""
    src = (ROOT / crate / "src" / "plugin.rs").read_text()
    out = []
    for pid, field in re.findall(r'#\[id = "([^"]+)"\]\s*(?:pub\s+)?(\w+)\s*:', src):
        if pid in settable or pid == "bypass":
            continue
        m = re.search(field + r':\s*(Float|Int|Bool)Param::new\(\s*"([^"]+)"(.*?)\)\s*(?:\.|,)', src, flags=re.S)
        entry = {"id": pid, "name": m.group(2) if m else pid,
                 "kind": {"Float": "float", "Int": "int", "Bool": "bool"}[m.group(1)] if m else "float"}
        r = re.search(r"min:\s*([-\d.e_]+)\s*,\s*max:\s*([-\d.e_]+)", m.group(3)) if m else None
        if r:
            entry["min"], entry["max"] = float(r.group(1).replace("_", "")), float(r.group(2).replace("_", ""))
        out.append(entry)
    return out


def unit_of(expr: str):
    """(unit, decimals) of one parameter's constructor expression."""
    s = expr.strip()
    m = re.search(r'\bf\([^,]+,\s*"([^"]*)",\s*(\d+)\)', s)
    if m:
        return m.group(1), int(m.group(2))
    m = re.search(r'\blin\("[^"]*",[^,]+,[^,]+,[^,]+,\s*"([^"]*)",\s*(\d+)\)', s)
    if m:
        return m.group(1), int(m.group(2))
    m = re.search(r'\blaw\(\d+,\s*(\d+),', s)
    if m:
        # gfx-ringmod: a catalogue id on its 0 - 1 scale, shown through its law (no unit stored)
        return "", int(m.group(1))
    for h, (u, d) in GATE_HELPERS.items():
        if re.match(r"\w+:\s*" + re.escape(h), s):
            return u, d
    if "IntParam" in s or re.match(r"\w+:\s*int\(", s):
        return "", 0
    u = re.search(r'with_unit\("([^"]*)"\)', s)
    d = re.search(r"v2s_f32_rounded\((\d+)\)", s) or re.search(r"\{v:\.(\d)\}", s)
    if u or d:
        return (u.group(1) if u else ""), (int(d.group(1)) if d else None)
    return "", None


# ---------- docs: README tables ----------

def doc_files(crate: str):
    files = [ROOT / crate / n for n in ("PARAMS.md", "README.md")]
    if crate in ("gfx-pitch-classic", "gfx-detune"):
        files.append(ROOT / "gfx-pitch" / "README.md")
    return [f for f in files if f.exists()]


def md_plain(s: str) -> str:
    s = re.sub(r"\[([^\]]+)\]\([^)]*\)", r"\1", s)
    s = s.replace("**", "").replace("`", "").replace("\\|", "|")
    return re.sub(r"\s+", " ", s).strip()


def first_sentence(s: str, limit: int = 160) -> str:
    """The first sentence of a role cell, without its cross-references (`depends: …`, `§2`)."""
    s = md_plain(s)
    s = re.sub(r"\s*\((?:depends|[^()]*§)[^()]*\)", "", s)
    depth, cut = 0, len(s)
    for k, ch in enumerate(s):
        depth += ch == "("
        depth -= ch == ")"
        if depth == 0 and ch == "." and (k + 1 == len(s) or s[k + 1] == " ") and not re.search(r"\d$", s[:k]):
            cut = k
            break
    out = s[:cut].strip().rstrip(".;:, ")
    if len(out) > limit:
        out = out[:limit].rsplit(" ", 1)[0] + "…"
    return out


def useful(h):
    """A help line worth showing: not a bare cross-reference (§2) nor a lone word."""
    return h if h and not re.fullmatch(r"§[\d.]+|\S{1,4}", h) else None


def doc_rows(crate: str) -> dict:
    """id -> {curve, role, smooth} from the first table row that documents it."""
    rows = {}
    for f in doc_files(crate):
        header = None
        for line in f.read_text().splitlines():
            if not line.startswith("|"):
                header = None
                continue
            cells = [c.strip() for c in re.split(r"(?<!\\)\|", line.strip())[1:-1]]
            if cells and cells[0].lower() in ("id", "`id`"):
                header = [c.lower() for c in cells]
                continue
            if header is None or set(cells[0]) <= set("-: "):
                continue
            m = re.match(r"`(\w+)`$", cells[0])
            if not m or m.group(1) in rows:
                continue
            get = lambda col: cells[header.index(col)] if col in header and header.index(col) < len(cells) else ""
            rows[m.group(1)] = {"curve": get("curve"), "role": get("role"), "smooth": get("smooth")}
    return rows


def depends_of(role: str, labels: dict, kinds: dict):
    m = re.search(r"depends:\s*`?(\w+)\s*(=|≠|!=)\s*([^`)\s,;]+)", md_plain(role) if "`" not in role else role.replace("`", ""))
    if not m or m.group(2) != "=":
        return None
    pid, val = m.group(1), m.group(3)
    if pid not in kinds:
        return None
    if kinds[pid] == "bool":
        return {"param": pid, "equals": val.lower() in ("on", "true", "1")}
    opts = labels.get(pid) or []
    hit = next((o for o in opts if o.lower() == val.lower()), None)
    return {"param": pid, "equals": hit} if hit else None


# ---------- docs: presets ----------

def chorus_presets(labels: dict) -> list:
    text = (ROOT / "gfx-chorus" / "VOICING.md").read_text()
    sec = text.split("## 6.", 1)[1].split("\n## ", 1)[0]
    out = []
    for line in sec.splitlines():
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if len(cells) < 7 or cells[0] in ("Preset",) or set(cells[0]) <= set("-: "):
            continue
        name, profile, mode, rate, depth, mix = cells[:6]
        num = lambda s: float(re.match(r"[\d.]+", s).group(0))
        modes, rates, depths = [m.strip() for m in mode.split("/")], rate.split("/"), depth.split("/")
        names = [name] if len(modes) == 1 else [f"Dimension {m.split()[-1]}" for m in modes]
        if len(modes) > 1:
            modes = [modes[0]] + [f"Dimension {m.strip()}" for m in modes[1:]]
        for k, nm in enumerate(names):
            p = {"profile": profile, "mode": modes[k], "rate": num(rates[min(k, len(rates) - 1)].strip()),
                 "depth": num(depths[min(k, len(depths) - 1)].strip()), "mix": num(mix)}
            if "mix_law" in mix:
                p["mix_law"] = re.search(r"mix_law`?\s*(\w+)", mix).group(1)
            for pid in ("profile", "mode", "mix_law"):
                if pid in p and p[pid] not in labels.get(pid, []):
                    raise SystemExit(f"gfx-chorus preset {nm}: {pid}={p[pid]!r} is not an option")
            out.append({"name": nm, "params": p})
    return out


# ---------- build ----------

PRESETS = ROOT / "presets"
# Pedals whose output level is absolute (gfx-leveler: its target): their presets never set these
# parameters, so switching presets never moves the lane's level (presets/README.md)
ABSOLUTE_LEVEL = {"gfx-leveler": ("target", "output")}
# Parameters no preset may carry, not even at their default: the complete export leaves them out, so loading a
# preset keeps what the player set or learned (descriptor flag `never_in_preset`; golem-contract.md). The
# leveler's absolute level, and gfx-suppressor's learned Fixed bank with the two gestures that write it.
NEVER_IN_PRESET = {
    "gfx-leveler": ABSOLUTE_LEVEL["gfx-leveler"],
    "gfx-suppressor": ("learn", "clear") + tuple(f"fix{n}_{k}" for n in range(1, 7) for k in ("hz", "cut", "w")),
}
INSTS = {"guitar", "bass", "voice", "keys", "drums", "any"}
GAINS = {"clean", "crunch", "high", "any"}
USES = {"rhythm", "lead", "solo", "ambient", "texture", "utility"}
TAGS = {"vintage", "modern", "subtle", "extreme", "lo-fi", "wide", "dark", "bright", "warm", "aggressive", "dreamy", "tight"}


def validate_presets(crate, presets, params, labels, blocks, errors):
    """The rules of presets/README.md; appends to `errors`."""
    genres = json.loads((PRESETS / "genres.json").read_text())["families"]
    seen, defaults = set(), set()
    for k, p in enumerate(presets):
        where = f"{crate} preset {p.get('id', k)}"
        pid = p.get("id", "")
        if not re.fullmatch(r"[a-z0-9-]{2,48}", pid):
            errors.append(f"{where}: bad id")
        if pid in seen:
            errors.append(f"{where}: duplicate id")
        seen.add(pid)
        if p.get("type") not in blocks:
            errors.append(f"{where}: type {p.get('type')!r} is not one of {blocks}")
        if not (0 < len(p.get("name", "")) <= 40):
            errors.append(f"{where}: name missing or over 40")
        if not (0 < len(p.get("desc", "")) <= 120):
            errors.append(f"{where}: desc missing or over 120")
        if p.get("inst") not in INSTS:
            errors.append(f"{where}: inst {p.get('inst')!r}")
        g = p.get("genres", [])
        if not (1 <= len(g) <= 3) or any(x not in genres for x in g):
            errors.append(f"{where}: genres {g} (1–3 family ids)")
        sub = p.get("subgenres", [])
        if len(sub) > 3 or any(not any(x in genres[f] for f in g) for x in sub):
            errors.append(f"{where}: subgenres {sub} (≤ 3, of its families)")
        if p.get("gain") not in GAINS:
            errors.append(f"{where}: gain {p.get('gain')!r}")
        if p.get("use") not in USES:
            errors.append(f"{where}: use {p.get('use')!r}")
        refs = p.get("refs", [])
        if len(refs) > 3:
            errors.append(f"{where}: more than 3 refs")
        for r in refs:
            if not r.get("artist") or not r.get("why") or len(r["why"]) > 80:
                errors.append(f"{where}: a ref needs artist and a why ≤ 80")
            if r.get("verified") and not r.get("source"):
                errors.append(f"{where}: verified ref without source ({r.get('artist')})")
            if "verified" not in r:
                errors.append(f"{where}: ref without 'verified' ({r.get('artist')})")
        if not isinstance(p.get("level_db"), (int, float)):
            errors.append(f"{where}: level_db missing")
        tags = p.get("tags", [])
        if len(tags) > 3 or any(t not in TAGS for t in tags):
            errors.append(f"{where}: tags {tags}")
        if len(p.get("notes", "")) > 200:
            errors.append(f"{where}: notes over 200")
        if p.get("default"):
            key = (p.get("type"), p.get("inst"))
            if key in defaults:
                errors.append(f"{where}: second default for {key}")
            defaults.add(key)
        for k2, v in p.get("params", {}).items():
            q = params.get(k2)
            if q is None:
                errors.append(f"{where}: unknown param {k2}")
            elif q["kind"] == "enum":
                # an IntParam exposed as a choice has its values as labels (as in the descriptor)
                opts = labels.get(k2) or [str(x) for x in range(int(q["min"]), int(q["max"]) + 1)]
                if v not in opts:
                    errors.append(f"{where}: {k2}={v!r} is not an option {opts}")
            elif q["kind"] == "bool":
                if not isinstance(v, bool):
                    errors.append(f"{where}: {k2} must be true / false")
            else:
                if not isinstance(v, (int, float)) or isinstance(v, bool) or not (q["min"] <= v <= q["max"]):
                    errors.append(f"{where}: {k2}={v!r} outside {q['min']}..{q['max']}")
        if not p.get("params"):
            errors.append(f"{where}: no params")
        # a pedal whose output level is absolute: a preset carries no level (presets/README.md)
        for k2 in ABSOLUTE_LEVEL.get(crate, ()):
            if k2 in p.get("params", {}):
                errors.append(f"{where}: sets {k2}; {crate}'s output level is absolute, its presets leave {k2} at its default")
        for k2 in NEVER_IN_PRESET.get(crate, ()):
            if k2 in p.get("params", {}) and k2 not in ABSOLUTE_LEVEL.get(crate, ()):
                errors.append(f"{where}: sets {k2}, which no preset may carry (NEVER_IN_PRESET)")


def complete(params, manifest_params, labels, skip=()):
    """Every parameter of the pedal but those in `skip` (NEVER_IN_PRESET): the preset's own values, the
    plugin's defaults for the rest. An exported preset is the whole sound, whatever was loaded before it."""
    out = {}
    for pid, q in manifest_params.items():
        if pid in skip:
            continue
        if pid in params:
            out[pid] = params[pid]
        elif q["kind"] == "enum":
            opts = labels.get(pid) or [str(x) for x in range(int(q["min"]), int(q["max"]) + 1)]
            out[pid] = opts[int(q["default"])]
        elif q["kind"] == "bool":
            out[pid] = bool(q["default"])
        else:
            out[pid] = q["default"]
    return out


def file_presets(crate, kinds, labels, blocks, errors, manifest_params):
    f = PRESETS / f"{crate}.json"
    if not f.exists():
        return None
    presets = json.loads(f.read_text()).get("presets", [])
    validate_presets(crate, presets, manifest_params, labels, blocks, errors)
    return [dict(p, params=complete(p.get("params", {}), manifest_params, labels, NEVER_IN_PRESET.get(crate, ()))) for p in presets]


def hand_presets(crate, kinds, labels, errors):
    out = json.loads((DATA / "groups.json").read_text()).get("presets", {}).get(crate, [])
    for p in out:
        for pid, v in p["params"].items():
            if pid not in kinds:
                errors.append(f"{crate}: preset {p['name']} sets unknown {pid}")
            elif kinds[pid] == "enum" and v not in (labels.get(pid) or []):
                errors.append(f"{crate}: preset {p['name']}: {pid}={v!r} is not an option")
    return out


def display_of(curve: str, unit: str, lo, hi) -> str:
    c = curve.strip().lower()
    if c in ("lin", "log"):
        return c
    u = unit.strip()
    if u in ("Hz", "kHz", "ms", "s") and lo and lo > 0 and hi / lo >= 20:
        return "log"
    return "lin"


def build(manifest: dict) -> tuple:
    bd = _load_build_data()
    faces = json.loads((DATA / "faces.json").read_text())["faces"]
    groups_all = json.loads((DATA / "groups.json").read_text())["groups"]
    errors, out = [], {}
    for crate, params in manifest["effects"].items():
        meta = plugin_meta(crate)
        labels = bd.enum_labels(crate)
        docs = doc_rows(crate)
        face = faces.get(crate)
        if face is None:
            errors.append(f"{crate}: no face in faces.json")
            continue
        face_ids = set(face.get("knobs", [])) | set(face.get("selectors", [])) | set(face.get("toggles", []))
        # sliders: every set the face can draw, and the level slider
        face_ids |= set(face.get("faders", [])) | {i for s in face.get("fader_sets", {}).get("sets", []) for i in s}
        face_ids |= {face["level_fader"]} if face.get("level_fader") else set()
        ids = [p["id"] for p in params]
        kinds = {p["id"]: p["kind"] for p in params}
        front = [i for i in ids if i in face_ids]
        for i in face_ids - set(ids):
            errors.append(f"{crate}: face draws {i}, which the plugin does not have")
        groups = groups_all.get(crate)
        if groups is None:
            errors.append(f"{crate}: no entry in groups.json")
            groups = []
        placed = {i: "front" for i in front}
        for g in groups:
            for i in g["params"]:
                if i not in kinds:
                    errors.append(f"{crate}: group {g['id']} lists {i}, which the plugin does not have")
                elif i in placed:
                    errors.append(f"{crate}: {i} is in {placed[i]} and in group {g['id']}")
                else:
                    placed[i] = g["id"]
            c = g.get("custom")
            if c is not None and (c not in g["params"] or kinds.get(c) != "bool"):
                errors.append(f"{crate}: group {g['id']}'s custom {c} must be a bool parameter of the group")
        for i in ids:
            if i not in placed:
                errors.append(f"{crate}: {i} is neither on the front panel nor in a group")

        help_extra = json.loads((DATA / "groups.json").read_text()).get("help", {}).get(crate, {})
        dep_extra = json.loads((DATA / "groups.json").read_text()).get("depends", {}).get(crate, {})
        gestures = json.loads((DATA / "groups.json").read_text()).get("gestures", {}).get(crate, [])
        for i in gestures:
            if kinds.get(i) != "bool":
                errors.append(f"{crate}: gesture {i} must be a bool parameter of the plugin")
        custom_of = {i: g["custom"] for g in groups if g.get("custom") for i in g["params"] if i != g["custom"]}
        pout = {}
        for p in params:
            i, kind = p["id"], p["kind"]
            unit, dec = meta["units"].get(i, ("", None))
            unit = unit.strip() or None
            d = docs.get(i, {})
            entry = {
                "name": p["name"],
                "kind": "float" if kind == "int" else kind,
                "min": p["min"], "max": p["max"], "default": p["default"],
                "unit": unit if kind in ("float", "int") else None,
                "display": display_of(d.get("curve", ""), unit or "", p["min"], p["max"]) if kind in ("float", "int") else None,
                "step": 1 if kind in ("int", "enum") or meta["ints"].get(i) else None,
                "decimals": 0 if kind in ("int", "enum", "bool") else dec,
                "options": None,
                "exp": bool(p.get("exp")),
                "structural": kind == "enum",
                "gesture": i in gestures,
                "never_in_preset": i in NEVER_IN_PRESET.get(crate, ()),
                "depends": None,
                "help": help_extra.get(i) or useful(first_sentence(d["role"]) if d.get("role") else None),
            }
            if kind == "float" and dec is None:
                errors.append(f"{crate}: {i} has no unit / decimals: plugin.rs's constructor was not read (one field per line)")
            if kind == "enum":
                opts = labels.get(i)
                if opts is None and meta["ints"].get(i):
                    # an IntParam the bench exposes as a choice: its values, as the plugin prints them
                    opts = [str(v) for v in range(int(p["min"]), int(p["max"]) + 1)]
                if not opts or len(opts) != p.get("options"):
                    errors.append(f"{crate}: {i} has {p.get('options')} options, plugin.rs labels {opts}")
                entry["options"] = opts
            dep = depends_of(d.get("role", ""), labels, kinds)
            hand = dep_extra.get(i)
            if hand:
                opts = labels.get(hand["param"]) or []
                if kinds.get(hand["param"]) == "enum" and hand["equals"] not in opts:
                    errors.append(f"{crate}: {i} depends on {hand['param']} = {hand['equals']!r}, not one of {opts}")
                dep = hand
            if i in custom_of:
                entry["depends"] = {"param": custom_of[i], "equals": True}
            elif dep:
                entry["depends"] = dep
            if entry["depends"] and entry["depends"]["param"] not in kinds:
                errors.append(f"{crate}: {i} depends on unknown {entry['depends']['param']}")
            pout[i] = entry
        out[crate] = {
            "name": meta["name"], "class_id": meta["class_id"], "blocks": face["blocks"],
            "front": front,
            "groups": [{"id": g["id"], "name": g["name"], "custom": g.get("custom"), "params": g["params"]} for g in groups],
            "params": pout,
            "meters": plugin_meters(crate, {p["id"] for p in params}),
            "presets": (file_presets(crate, kinds, labels, face["blocks"], errors, {p["id"]: p for p in params})
                        or (chorus_presets(labels) if crate == "gfx-chorus" else hand_presets(crate, kinds, labels, errors))),
        }
    return out, errors


def render(desc: dict) -> str:
    head = {"_comment": "Generated by visuals/tools/build-descriptors.py from the code (gfx-bench manifest, plugin.rs), "
                        "faces.json, groups.json and each crate's parameter tables. Do not edit.",
            "descriptors": desc}
    return json.dumps(head, ensure_ascii=False, indent=1) + "\n"


# ---------- hand: data/ai.json -> data/ai-guide.json ----------

AI_GUIDE_VERSION = 1
AI_ROLES = ("guitar", "bass", "voice", "keys", "drums")
AI_POSITIONS = ("input", "pre-amp", "amp", "post-amp", "time", "master", "utility")
AI_CPU = ("light", "medium", "heavy")
AI_FIELDS = {"purpose", "roles", "position", "position_note", "pairs_well_with", "avoid", "cpu", "cpu_note", "setup_only"}
KEBAB = re.compile(r"^[a-z0-9]+(-[a-z0-9]+)*$")


def bundled_crates() -> list:
    """The crates bundler.toml ships, in its order."""
    return re.findall(r"^\[(gfx-[a-z0-9-]+)\]", (ROOT / "bundler.toml").read_text(), re.M)


def build_ai(desc: dict) -> tuple:
    """ai-guide.json from data/ai.json and the descriptors; returns (guide, errors)."""
    src = json.loads((DATA / "ai.json").read_text())
    errors = []
    excluded = src.get("excluded", {})
    pedals_src = src.get("pedals", {})
    bundled = bundled_crates()
    blocks = {b for d in desc.values() for b in d["blocks"]}
    blocks |= {e["type"] for e in json.loads((DATA / "golem-blocks.json").read_text())["effects"]}
    known = set(desc) | blocks

    def text(where, value, limit):
        if not isinstance(value, str) or not value.strip():
            errors.append(f"ai.json: {where} must be a non-empty string")
        elif len(value) > limit:
            errors.append(f"ai.json: {where} is {len(value)} chars, the limit is {limit}")

    for crate in bundled:
        if crate not in pedals_src and crate not in excluded:
            errors.append(f"ai.json: bundled pedal {crate} has no entry (add one to visuals/data/ai.json)")
    for crate in list(pedals_src) + list(excluded):
        if crate not in bundled or crate not in desc:
            errors.append(f"ai.json: {crate} is not a bundled pedal crate with a descriptor")
    for crate in set(pedals_src) & set(excluded):
        errors.append(f"ai.json: {crate} is both a pedal and excluded")

    pedals = {}
    for crate, e in pedals_src.items():
        if crate not in desc:
            continue
        w = crate
        for k in set(e) - AI_FIELDS:
            errors.append(f"ai.json: {w} has unknown field {k}")
        text(f"{w}.purpose", e.get("purpose"), 160)
        roles = e.get("roles")
        if not roles or not isinstance(roles, list) or any(r not in AI_ROLES for r in roles) or len(set(roles)) != len(roles):
            errors.append(f"ai.json: {w}.roles must be a non-empty subset of {list(AI_ROLES)}, got {roles}")
        if e.get("position") not in AI_POSITIONS:
            errors.append(f"ai.json: {w}.position must be one of {list(AI_POSITIONS)}, got {e.get('position')!r}")
        if "position_note" in e:
            text(f"{w}.position_note", e["position_note"], 120)
        if e.get("cpu") not in AI_CPU:
            errors.append(f"ai.json: {w}.cpu must be one of {list(AI_CPU)}, got {e.get('cpu')!r}")
        if "cpu_note" in e:
            text(f"{w}.cpu_note", e["cpu_note"], 120)
        for field, extra in (("pairs_well_with", set()), ("avoid", {"self-stack"})):
            items = e.get(field)
            if not isinstance(items, list):
                errors.append(f"ai.json: {w}.{field} must be a list")
                continue
            for n, it in enumerate(items):
                if it.get("id") not in known | extra or it.get("id") == crate:
                    errors.append(f"ai.json: {w}.{field}[{n}].id {it.get('id')!r} is not a crate or block type"
                                  + (" (use self-stack)" if it.get("id") == crate else ""))
                text(f"{w}.{field}[{n}].why", it.get("why"), 100)
                if set(it) - {"id", "why"}:
                    errors.append(f"ai.json: {w}.{field}[{n}] has unknown fields {sorted(set(it) - {'id', 'why'})}")
        so = e.get("setup_only")
        if so is not None:
            if not isinstance(so, list) or not so:
                errors.append(f"ai.json: {w}.setup_only must be a non-empty list of parameter ids")
            else:
                for i in so:
                    if i not in desc[crate]["params"]:
                        errors.append(f"ai.json: {w}.setup_only names {i!r}, not a parameter of {crate}")
        out = {"crate": crate, "name": desc[crate]["name"], "blocks": desc[crate]["blocks"]}
        for k in ("purpose", "roles", "position", "position_note", "pairs_well_with", "avoid", "cpu", "cpu_note", "setup_only"):
            if k in e:
                out[k] = e[k]
        out["presets"] = len(desc[crate]["presets"])
        pedals[crate] = out

    ids = set()
    for n, r in enumerate(src.get("rules", [])):
        rid = r.get("id")
        if not isinstance(rid, str) or not KEBAB.match(rid):
            errors.append(f"ai.json: rules[{n}].id {rid!r} must be kebab-case")
        elif rid in ids:
            errors.append(f"ai.json: rule {rid} is defined twice")
        ids.add(rid)
        text(f"rule {rid}.text", r.get("text"), 200)
        at = r.get("applies_to")
        if not isinstance(at, list) or not at:
            errors.append(f"ai.json: rule {rid}.applies_to must be a non-empty list")
        else:
            for i in at:
                if i not in known:
                    errors.append(f"ai.json: rule {rid}.applies_to names {i!r}, not a crate or block type")
        if set(r) - {"id", "text", "applies_to"}:
            errors.append(f"ai.json: rule {rid} has unknown fields {sorted(set(r) - {'id', 'text', 'applies_to'})}")
    if not ids:
        errors.append("ai.json: no rules")

    guide = {
        "_comment": "Generated by visuals/tools/build-descriptors.py from visuals/data/ai.json (hand-curated from each "
                    "crate's README) and descriptors.json. golem.fm's patch AI reads it with descriptors.json to choose "
                    "blocks and presets; copy it with the sync tool at a commit. Do not edit.",
        "version": AI_GUIDE_VERSION,
        "pedals": pedals,
        "rules": [{"id": r["id"], "text": r["text"], "applies_to": r["applies_to"]} for r in src.get("rules", [])],
    }
    return guide, errors


def validate_file(path):
    """Checks one presets/<crate>.json against the crate's code; prints the errors."""
    bd = _load_build_data()
    crate = Path(path).stem
    manifest = json.loads((DATA / "manifest.json").read_text())["effects"]
    faces = json.loads((DATA / "faces.json").read_text())["faces"]
    if crate not in manifest or crate not in faces:
        print(f"{crate}: unknown crate")
        return 1
    params = {p["id"]: p for p in manifest[crate]}
    errors = []
    presets = json.loads(Path(path).read_text()).get("presets", [])
    validate_presets(crate, presets, params, bd.enum_labels(crate), faces[crate]["blocks"], errors)
    print("\n".join(errors) if errors else f"{crate}: {len(presets)} presets OK")
    return 1 if errors else 0


def main(argv):
    if "--validate" in argv:
        return max(validate_file(f) for f in argv[argv.index("--validate") + 1:])
    if "--manifest" in argv:
        res = subprocess.run(["cargo", "run", "-q", "-p", "gfx-bench", "--", "manifest"], cwd=ROOT, capture_output=True, text=True)
        if res.returncode:
            print(res.stderr, file=sys.stderr)
            return 1
        (DATA / "manifest.json").write_text(res.stdout)
    manifest = json.loads((DATA / "manifest.json").read_text())
    desc, errors = build(manifest)
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    guide, errors = build_ai(desc)
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    outputs = {DATA / "descriptors.json": render(desc),
               DATA / "ai-guide.json": json.dumps(guide, ensure_ascii=False, indent=1) + "\n"}
    if "--check" in argv:
        stale = [t.name for t, text in outputs.items() if not t.exists() or t.read_text() != text]
        if stale:
            print(f"{', '.join(stale)} out of date: run visuals/tools/build-descriptors.py", file=sys.stderr)
            return 1
        print("descriptors.json and ai-guide.json are current")
        return 0
    for target, text in outputs.items():
        target.write_text(text)
    n = sum(len(d["params"]) for d in desc.values())
    nohelp = [f"{c}.{i}" for c, d in desc.items() for i, p in d["params"].items() if not p["help"]]
    print(f"{len(desc)} pedals, {n} parameters, {sum(len(d['groups']) for d in desc.values())} groups; "
          f"{sum(len(d['presets']) for d in desc.values())} presets; {len(nohelp)} without help")
    if nohelp:
        print("  no help: " + ", ".join(nohelp))
    print(f"ai-guide.json: {len(guide['pedals'])} pedals, {len(guide['rules'])} rules")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
