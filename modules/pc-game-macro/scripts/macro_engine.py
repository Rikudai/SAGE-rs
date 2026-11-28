"""
Hierarchical Verified Macro Engine & Voyager Skill Library for S.A.G.E.

Contract (docs/modules/MODULE_SYSTEM.md):
- Executed via: python.exe scripts/macro_engine.py --tool <tool_name>
- Reads JSON arguments from environment variable SAGE_TOOL_ARGS
- Reads module root directory from SAGE_MODULE_DIR (defaults to parent of scripts/)
- Outputs clean UTF-8 JSON to stdout and exits with code 0 on success.

Tools implemented:
1. macro_capture_grid
2. macro_execute_verified
3. macro_run_preset
4. macro_save_preset
5. macro_navigate_minimap
6. macro_list_presets
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
import time
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple

# Ensure UTF-8 stdout on Windows
if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")

# Ensure sibling scripts are importable regardless of CWD
_SCRIPT_DIR = Path(__file__).resolve().parent
if str(_SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(_SCRIPT_DIR))

from input_driver import DirectInputDriver, KillSwitchError, get_screen_size
from vision_helper import (
    analyze_minimap_waypoint,
    capture_region,
    compute_frame_signature,
    diff_frames,
    draw_som_grid,
    grid_cell_to_xy,
    resolve_roi,
    save_frame_png,
)

# ---------------------------------------------------------------------------
# Configuration & Path Helpers
# ---------------------------------------------------------------------------

def get_module_dir() -> Path:
    env_dir = os.environ.get("SAGE_MODULE_DIR")
    if env_dir:
        return Path(env_dir).resolve()
    return _SCRIPT_DIR.parent


def load_config(module_dir: Path) -> Dict[str, Any]:
    cfg_path = module_dir / "config.json"
    if cfg_path.is_file():
        try:
            with cfg_path.open("r", encoding="utf-8") as f:
                data = json.load(f)
                if isinstance(data, dict):
                    return data
        except Exception:
            pass
    return {}


def get_captures_dir(module_dir: Path, cfg: Dict[str, Any]) -> Path:
    rel = cfg.get("captures_dir", "captures")
    cap_dir = Path(rel)
    if not cap_dir.is_absolute():
        cap_dir = module_dir / cap_dir
    cap_dir.mkdir(parents=True, exist_ok=True)
    return cap_dir


def prune_old_captures(cap_dir: Path, max_retained: int = 20) -> None:
    try:
        pngs = sorted(cap_dir.glob("*.png"), key=lambda p: p.stat().st_mtime, reverse=True)
        for old in pngs[max(1, int(max_retained)) :]:
            old.unlink(missing_ok=True)
    except Exception:
        pass


def sanitize_slug(raw: str, fallback: str = "capture") -> str:
    cleaned = re.sub(r"[^a-zA-Z0-9_-]+", "_", str(raw).strip()).strip("_")
    return cleaned[:48] if cleaned else fallback


# ---------------------------------------------------------------------------
# Preset Library (Voyager Skill Library in macros/*.json)
# ---------------------------------------------------------------------------

def load_all_presets(module_dir: Path) -> Dict[str, Dict[str, Any]]:
    """
    Scan macros/*.json and return a dict mapping preset_name -> preset_spec.
    Supports both multi-preset files ({game, presets: {name: {...}}}) and
    single-preset files ({name, steps, ...}).
    """
    macros_dir = module_dir / "macros"
    catalog: Dict[str, Dict[str, Any]] = {}
    if not macros_dir.is_dir():
        return catalog

    for jf in sorted(macros_dir.glob("*.json")):
        try:
            with jf.open("r", encoding="utf-8") as f:
                data = json.load(f)
        except Exception:
            continue

        if not isinstance(data, dict):
            continue

        if isinstance(data.get("presets"), dict):
            file_game = data.get("game", "general")
            for pname, pspec in data["presets"].items():
                if not isinstance(pspec, dict):
                    continue
                entry = dict(pspec)
                entry.setdefault("name", pname)
                entry.setdefault("game", file_game)
                entry["_file"] = jf.name
                catalog[pname] = entry
        elif isinstance(data.get("name"), str) and isinstance(data.get("steps"), list):
            entry = dict(data)
            entry.setdefault("game", "general")
            entry["_file"] = jf.name
            catalog[entry["name"]] = entry

    return catalog


_PLACEHOLDER_FULL_RE = re.compile(r"^\{\{\s*([a-zA-Z0-9_]+)\s*\}\}$")
_PLACEHOLDER_INLINE_RE = re.compile(r"\{\{\s*([a-zA-Z0-9_]+)\s*\}\}")


def substitute_params(obj: Any, params: Dict[str, Any]) -> Any:
    """Recursively substitute {{param}} placeholders inside steps."""
    if isinstance(obj, str):
        m_full = _PLACEHOLDER_FULL_RE.match(obj)
        if m_full:
            key = m_full.group(1)
            if key not in params:
                raise ValueError(f"Missing required preset parameter: '{key}'")
            return params[key]

        def _repl(match: re.Match) -> str:
            key = match.group(1)
            if key not in params:
                raise ValueError(f"Missing required preset parameter: '{key}'")
            return str(params[key])

        return _PLACEHOLDER_INLINE_RE.sub(_repl, obj)

    if isinstance(obj, list):
        return [substitute_params(item, params) for item in obj]
    if isinstance(obj, dict):
        return {k: substitute_params(v, params) for k, v in obj.items()}
    return obj


# ---------------------------------------------------------------------------
# Tool 1: macro_capture_grid
# ---------------------------------------------------------------------------

def tool_capture_grid(args: Dict[str, Any], module_dir: Path, cfg: Dict[str, Any]) -> Dict[str, Any]:
    roi = args.get("roi", "full")
    overlay_grid = bool(args.get("overlay_grid", True))
    grid_cols = int(args.get("grid_cols", cfg.get("default_grid_cols", 8)))
    grid_rows = int(args.get("grid_rows", cfg.get("default_grid_rows", 6)))
    max_width = int(args.get("max_width", cfg.get("capture_max_width", 1024)))
    save_name = sanitize_slug(args.get("save_name", ""), fallback="")

    frame, meta = capture_region(roi=roi, config_rois=cfg.get("rois"), max_width=max_width)
    sig = compute_frame_signature(frame)

    if overlay_grid:
        draw_som_grid(frame, cols=grid_cols, rows=grid_rows)

    cap_dir = get_captures_dir(module_dir, cfg)
    ts = time.strftime("%Y%m%d_%H%M%S")
    ms = int((time.time() % 1.0) * 1000)
    tag = f"_{save_name}" if save_name else f"_{meta['roi']}"
    filename = f"cap_{ts}_{ms:03d}{tag}.png"
    out_path = str(cap_dir / filename)
    save_frame_png(frame, out_path)
    prune_old_captures(cap_dir, int(cfg.get("max_retained_captures", 20)))

    return {
        "status": "ok",
        "spoken": f"Tela capturada ({meta['roi']}, {frame.width}x{frame.height}).",
        "path": out_path,
        "width": frame.width,
        "height": frame.height,
        "screen_width": meta["screen_width"],
        "screen_height": meta["screen_height"],
        "roi": meta["roi"],
        "roi_box": meta["roi_box"],
        "overlay_grid": overlay_grid,
        "grid_cols": grid_cols,
        "grid_rows": grid_rows,
        "frame_hash": sig["hash"],
        "capture_backend": meta["capture_backend"],
    }


# ---------------------------------------------------------------------------
# Tool 2: macro_execute_verified
# ---------------------------------------------------------------------------

def _run_single_step(
    driver: DirectInputDriver,
    step: Dict[str, Any],
    cfg: Dict[str, Any],
    default_grid_roi: Any,
    default_grid_cols: int,
    default_grid_rows: int,
    last_sig_holder: Dict[str, Any],
) -> Dict[str, Any]:
    action = str(step.get("action") or step.get("type") or "").strip().lower()
    if not action:
        raise ValueError(f"Step missing 'action' field: {step}")

    driver.check_kill_switch()
    info: Dict[str, Any] = {"action": action, "ok": True}

    if action == "key_tap":
        key = str(step["key"])
        hold_ms = step.get("hold_ms")
        driver.key_tap(key, hold_ms=int(hold_ms) if hold_ms is not None else None)
        info["key"] = key

    elif action == "key_hold":
        key = str(step["key"])
        dur = int(step.get("duration_ms", step.get("ms", 500)))
        driver.key_hold(key, duration_ms=dur)
        info.update({"key": key, "duration_ms": dur})

    elif action == "key_down":
        key = str(step["key"])
        driver.key_down(key)
        info["key"] = key

    elif action == "key_up":
        key = str(step["key"])
        driver.key_up(key)
        info["key"] = key

    elif action == "key_combo":
        keys = step.get("keys", [])
        hold_ms = step.get("hold_ms")
        driver.key_combo(keys, hold_ms=int(hold_ms) if hold_ms is not None else None)
        info["keys"] = keys

    elif action == "click_grid":
        cell = str(step["cell"])
        roi = step.get("roi", default_grid_roi)
        cols = int(step.get("grid_cols", default_grid_cols))
        rows = int(step.get("grid_rows", default_grid_rows))
        button = str(step.get("button", "left"))
        clicks = int(step.get("clicks", 1))
        hold_ms = int(step.get("hold_ms", 45))
        screen_w, screen_h = get_screen_size()
        _, roi_box = resolve_roi(roi, cfg.get("rois"))
        px, py = grid_cell_to_xy(cell, screen_w, screen_h, roi_box, cols, rows)
        driver.mouse_click(x=px, y=py, button=button, clicks=clicks, hold_ms=hold_ms)
        info.update({"cell": cell, "x": px, "y": py, "button": button, "clicks": clicks})

    elif action == "click_xy":
        button = str(step.get("button", "left"))
        clicks = int(step.get("clicks", 1))
        hold_ms = int(step.get("hold_ms", 45))
        x = step.get("x")
        y = step.get("y")
        if x is not None and y is not None and bool(step.get("normalized", False)):
            sw, sh = get_screen_size()
            x = int(round(float(x) * sw))
            y = int(round(float(y) * sh))
        driver.mouse_click(
            x=int(x) if x is not None else None,
            y=int(y) if y is not None else None,
            button=button,
            clicks=clicks,
            hold_ms=hold_ms,
        )
        info.update({"x": x, "y": y, "button": button, "clicks": clicks})

    elif action == "mouse_hold":
        button = str(step.get("button", "left"))
        dur = int(step.get("duration_ms", step.get("ms", 500)))
        x = step.get("x")
        y = step.get("y")
        driver.mouse_hold(
            button=button,
            duration_ms=dur,
            x=int(x) if x is not None else None,
            y=int(y) if y is not None else None,
        )
        info.update({"button": button, "duration_ms": dur})

    elif action == "mouse_move_abs":
        x = step["x"]
        y = step["y"]
        if bool(step.get("normalized", False)):
            sw, sh = get_screen_size()
            x = int(round(float(x) * sw))
            y = int(round(float(y) * sh))
        driver.mouse_move_abs(int(x), int(y))
        info.update({"x": int(x), "y": int(y)})

    elif action == "mouse_move_rel":
        dx = int(step.get("dx", 0))
        dy = int(step.get("dy", 0))
        steps = int(step.get("steps", 12))
        dur = int(step.get("duration_ms", 160))
        driver.mouse_move_rel(dx=dx, dy=dy, steps=steps, duration_ms=dur)
        info.update({"dx": dx, "dy": dy, "steps": steps, "duration_ms": dur})

    elif action == "mouse_scroll":
        delta = int(step.get("delta", 0))
        horiz = bool(step.get("horizontal", False))
        driver.mouse_scroll(delta=delta, horizontal=horiz)
        info.update({"delta": delta, "horizontal": horiz})

    elif action == "type_text":
        text = str(step.get("text", ""))
        interval_ms = int(step.get("interval_ms", 20))
        driver.type_text(text=text, interval_ms=interval_ms)
        info.update({"length": len(text)})

    elif action in ("wait_ms", "wait", "sleep"):
        ms = int(step.get("ms", step.get("duration_ms", 250)))
        driver.sleep_checked(ms)
        info["ms"] = ms

    elif action == "verify_changed":
        roi = step.get("roi", "full")
        thresh = float(step.get("threshold", cfg.get("tokengate_diff_threshold", 0.015)))
        frame_now, _ = capture_region(roi=roi, config_rois=cfg.get("rois"), max_width=512)
        sig_now = compute_frame_signature(frame_now)
        prev = last_sig_holder.get("sig")
        if prev is not None:
            diff = diff_frames(prev, sig_now, threshold=thresh)
        else:
            diff = {"screen_changed": False, "diff_score": 0.0, "threshold": thresh}
        last_sig_holder["sig"] = sig_now
        info.update(diff)

    else:
        raise ValueError(f"Unsupported macro step action: '{action}'")

    return info


def tool_execute_verified(args: Dict[str, Any], module_dir: Path, cfg: Dict[str, Any]) -> Dict[str, Any]:
    steps = args.get("steps")
    if not isinstance(steps, list) or not steps:
        raise ValueError("'steps' must be a non-empty list of step objects.")

    verify_changed = bool(args.get("verify_changed", True))
    verify_roi = args.get("verify_roi", "full")
    diff_threshold = float(args.get("diff_threshold", cfg.get("tokengate_diff_threshold", 0.015)))
    grid_roi = args.get("grid_roi", "full")
    grid_cols = int(args.get("grid_cols", cfg.get("default_grid_cols", 8)))
    grid_rows = int(args.get("grid_rows", cfg.get("default_grid_rows", 6)))
    capture_after = bool(args.get("capture_after", False))
    step_delay_ms = int(args.get("step_delay_ms", cfg.get("default_step_delay_ms", 35)))

    kill_keys = cfg.get("kill_switch_keys", ["pause", "f12"])
    default_hold = int(cfg.get("default_key_hold_ms", 55))

    before_sig: Optional[Dict[str, Any]] = None
    if verify_changed:
        f_before, _ = capture_region(roi=verify_roi, config_rois=cfg.get("rois"), max_width=512)
        before_sig = compute_frame_signature(f_before)

    last_sig_holder: Dict[str, Any] = {"sig": before_sig}
    step_results: List[Dict[str, Any]] = []
    killed_by_user = False
    error_msg: Optional[str] = None

    with DirectInputDriver(kill_switch_keys=kill_keys, default_hold_ms=default_hold) as driver:
        try:
            for idx, step in enumerate(steps):
                if not isinstance(step, dict):
                    raise ValueError(f"Step #{idx} must be a JSON object.")
                res = _run_single_step(
                    driver=driver,
                    step=step,
                    cfg=cfg,
                    default_grid_roi=grid_roi,
                    default_grid_cols=grid_cols,
                    default_grid_rows=grid_rows,
                    last_sig_holder=last_sig_holder,
                )
                step_results.append(res)
                if step_delay_ms > 0 and idx + 1 < len(steps):
                    driver.sleep_checked(step_delay_ms)
        except KillSwitchError as ks:
            killed_by_user = True
            error_msg = str(ks)
        finally:
            driver.release_all_keys()

    after_sig: Optional[Dict[str, Any]] = None
    diff_info: Dict[str, Any] = {
        "screen_changed": None,
        "diff_score": None,
        "threshold": diff_threshold,
    }
    after_path: Optional[str] = None

    if verify_changed or capture_after:
        max_w = int(cfg.get("capture_max_width", 1024)) if capture_after else 512
        f_after, _ = capture_region(roi=verify_roi, config_rois=cfg.get("rois"), max_width=max_w)
        after_sig = compute_frame_signature(f_after)
        if verify_changed and before_sig is not None:
            diff_info = diff_frames(before_sig, after_sig, threshold=diff_threshold)
        if capture_after:
            cap_dir = get_captures_dir(module_dir, cfg)
            ts = time.strftime("%Y%m%d_%H%M%S")
            after_path = str(cap_dir / f"after_{ts}.png")
            save_frame_png(f_after, after_path)
            prune_old_captures(cap_dir, int(cfg.get("max_retained_captures", 20)))

    status = "aborted_kill_switch" if killed_by_user else "ok"
    spoken = (
        "Execução abortada pelo kill-switch de emergência. Todas as teclas foram soltas."
        if killed_by_user
        else (
            f"Macro executado ({len(step_results)}/{len(steps)} passos). "
            + (
                f"Tela mudou={diff_info['screen_changed']} (diff={diff_info['diff_score']})."
                if verify_changed
                else "Sem verificação visual."
            )
        )
    )

    out: Dict[str, Any] = {
        "status": status,
        "spoken": spoken,
        "steps_executed": len(step_results),
        "steps_total": len(steps),
        "step_results": step_results,
        "screen_changed": diff_info.get("screen_changed"),
        "diff_score": diff_info.get("diff_score"),
        "before_hash": before_sig["hash"] if before_sig else None,
        "after_hash": after_sig["hash"] if after_sig else None,
        "killed_by_user": killed_by_user,
    }
    if error_msg:
        out["message"] = error_msg
    if after_path:
        out["after_image_path"] = after_path
    return out


# ---------------------------------------------------------------------------
# Tool 3: macro_run_preset
# ---------------------------------------------------------------------------

def tool_run_preset(args: Dict[str, Any], module_dir: Path, cfg: Dict[str, Any]) -> Dict[str, Any]:
    preset_name = str(args.get("preset", "")).strip()
    if not preset_name:
        raise ValueError("Parameter 'preset' is required.")

    catalog = load_all_presets(module_dir)
    if preset_name not in catalog:
        raise ValueError(
            f"Preset '{preset_name}' not found. Available: {sorted(catalog.keys())}"
        )

    preset = catalog[preset_name]
    provided_params = args.get("params") or {}
    if not isinstance(provided_params, dict):
        raise ValueError("Parameter 'params' must be a JSON object.")

    merged_params: Dict[str, Any] = {}
    spec_params = preset.get("parameters") or {}
    if isinstance(spec_params, dict):
        for k, v in spec_params.items():
            if isinstance(v, dict) and "default" in v:
                merged_params[k] = v["default"]
            elif not isinstance(v, dict):
                merged_params[k] = v
    merged_params.update(provided_params)

    resolved_steps = substitute_params(preset.get("steps", []), merged_params)

    exec_args: Dict[str, Any] = {
        "steps": resolved_steps,
        "verify_changed": args.get("verify_changed", preset.get("verify_changed", True)),
        "verify_roi": args.get("verify_roi", preset.get("verify_roi", "full")),
        "grid_roi": args.get("grid_roi", preset.get("grid_roi", "full")),
        "grid_cols": args.get("grid_cols", preset.get("grid_cols", cfg.get("default_grid_cols", 8))),
        "grid_rows": args.get("grid_rows", preset.get("grid_rows", cfg.get("default_grid_rows", 6))),
        "capture_after": bool(args.get("capture_after", False)),
    }
    res = tool_execute_verified(exec_args, module_dir, cfg)
    res["preset"] = preset_name
    res["preset_file"] = preset.get("_file")
    res["params_used"] = merged_params
    return res


# ---------------------------------------------------------------------------
# Tool 4: macro_save_preset (Voyager Skill Library)
# ---------------------------------------------------------------------------

def tool_save_preset(args: Dict[str, Any], module_dir: Path, cfg: Dict[str, Any]) -> Dict[str, Any]:
    raw_name = str(args.get("name", "")).strip()
    if not raw_name:
        raise ValueError("Parameter 'name' is required.")
    name = sanitize_slug(raw_name, fallback="")
    if not name:
        raise ValueError("Preset 'name' must contain alphanumeric characters.")

    steps = args.get("steps")
    if not isinstance(steps, list) or not steps:
        raise ValueError("Parameter 'steps' must be a non-empty list.")

    game = sanitize_slug(str(args.get("game", "custom")), fallback="custom")
    description = str(args.get("description", f"Saved macro preset '{name}'.")).strip()
    parameters = args.get("parameters") or {}
    verify_changed = bool(args.get("verify_changed", True))
    overwrite = bool(args.get("overwrite", True))

    macros_dir = module_dir / "macros"
    macros_dir.mkdir(parents=True, exist_ok=True)

    raw_file = args.get("file")
    if raw_file:
        fname = sanitize_slug(Path(str(raw_file)).stem, fallback=name) + ".json"
    else:
        fname = f"{name}.json"

    target = (macros_dir / fname).resolve()
    if target.parent != macros_dir.resolve():
        raise ValueError("Invalid preset file path (must reside inside macros/).")

    if target.exists():
        with target.open("r", encoding="utf-8") as f:
            existing = json.load(f)
        if isinstance(existing, dict) and isinstance(existing.get("presets"), dict):
            if name in existing["presets"] and not overwrite:
                raise ValueError(f"Preset '{name}' already exists and overwrite=false.")
            existing["presets"][name] = {
                "description": description,
                "game": game,
                "verify_changed": verify_changed,
                "parameters": parameters,
                "steps": steps,
            }
            payload = existing
        else:
            if not overwrite:
                raise ValueError(f"Preset file '{fname}' already exists and overwrite=false.")
            payload = {
                "game": game,
                "presets": {
                    name: {
                        "description": description,
                        "game": game,
                        "verify_changed": verify_changed,
                        "parameters": parameters,
                        "steps": steps,
                    }
                },
            }
    else:
        payload = {
            "game": game,
            "presets": {
                name: {
                    "description": description,
                    "game": game,
                    "verify_changed": verify_changed,
                    "parameters": parameters,
                    "steps": steps,
                }
            },
        }

    with target.open("w", encoding="utf-8") as f:
        json.dump(payload, f, ensure_ascii=False, indent=2)

    return {
        "status": "ok",
        "spoken": f"Preset '{name}' salvo na biblioteca Voyager ({fname}).",
        "name": name,
        "file": fname,
        "path": str(target),
        "step_count": len(steps),
    }


# ---------------------------------------------------------------------------
# Tool 5: macro_navigate_minimap (Zero-Token Local Steering / Autopilot Loop)
# ---------------------------------------------------------------------------

def tool_navigate_minimap(args: Dict[str, Any], module_dir: Path, cfg: Dict[str, Any]) -> Dict[str, Any]:
    mode = str(args.get("mode", "cinematic_autopilot")).strip().lower()
    if mode not in ("cinematic_autopilot", "active_steer"):
        raise ValueError("Parameter 'mode' must be 'cinematic_autopilot' or 'active_steer'.")

    color_profile = str(args.get("color_profile", "rdr2_red_gps")).strip()
    roi = args.get("roi", "minimap")
    max_duration_secs = max(3.0, min(110.0, float(args.get("max_duration_secs", 45.0))))
    check_interval_ms = max(250, min(3000, int(args.get("check_interval_ms", 800))))
    arrival_confirm_checks = max(1, min(10, int(args.get("arrival_confirm_checks", 3))))
    steer_step_px = max(10, min(250, int(args.get("steer_step_px", 45))))

    forward_key = str(args.get("forward_key", "w"))
    sprint_key = str(args.get("sprint_key", "shift"))
    cinematic_key = str(args.get("cinematic_key", "v"))

    kill_keys = cfg.get("kill_switch_keys", ["pause", "f12"])
    default_hold = int(cfg.get("default_key_hold_ms", 55))

    start_time = time.perf_counter()
    deadline = start_time + max_duration_secs
    checks = 0
    missing_streak = 0
    arrived = False
    reason = "timeout"
    last_state: Dict[str, Any] = {}
    killed_by_user = False

    with DirectInputDriver(kill_switch_keys=kill_keys, default_hold_ms=default_hold) as driver:
        try:
            if mode == "cinematic_autopilot":
                # Build forward momentum on road, then hold V to engage RDR2 cinematic autopilot
                driver.key_down(forward_key)
                driver.sleep_checked(350)
                driver.key_tap(sprint_key, hold_ms=70)
                driver.sleep_checked(350)
                driver.key_tap(sprint_key, hold_ms=70)
                driver.sleep_checked(350)
                driver.key_hold(cinematic_key, duration_ms=1650)
                driver.key_up(forward_key)
            else:
                driver.key_down(forward_key)

            while time.perf_counter() < deadline:
                driver.check_kill_switch()
                frame, _ = capture_region(roi=roi, config_rois=cfg.get("rois"), max_width=320)
                state = analyze_minimap_waypoint(
                    frame,
                    color_profile=color_profile,
                    config_profiles=cfg.get("color_profiles"),
                )
                checks += 1
                last_state = state

                if not state["has_route"]:
                    missing_streak += 1
                    if missing_streak >= arrival_confirm_checks:
                        arrived = True
                        reason = "arrived_route_cleared"
                        break
                else:
                    missing_streak = 0
                    if mode == "active_steer":
                        steering = state["steering"]
                        strength = float(state.get("turn_strength", 0.5))
                        delta = max(12, int(round(steer_step_px * max(0.35, strength))))
                        if steering == "left":
                            driver.mouse_move_rel(dx=-delta, dy=0, steps=6, duration_ms=90)
                        elif steering == "right":
                            driver.mouse_move_rel(dx=delta, dy=0, steps=6, duration_ms=90)

                driver.sleep_checked(check_interval_ms)

            if arrived and mode == "cinematic_autopilot":
                # Exit cinematic camera cleanly on arrival
                driver.key_tap(cinematic_key, hold_ms=65)

        except KillSwitchError as ks:
            killed_by_user = True
            reason = f"kill_switch: {ks}"
        finally:
            driver.release_all_keys()

    elapsed = round(time.perf_counter() - start_time, 2)
    status = "aborted_kill_switch" if killed_by_user else "ok"
    if killed_by_user:
        spoken = "Navegação abortada pelo kill-switch. Todas as teclas foram liberadas."
    elif arrived:
        spoken = f"Navegação concluída em {elapsed}s com 0 tokens de LLM (rota finalizada)."
    else:
        spoken = f"Loop de navegação encerrado após {elapsed}s ({reason}). Verifique o minimapa."

    return {
        "status": status,
        "spoken": spoken,
        "mode": mode,
        "arrived": arrived,
        "reason": reason,
        "elapsed_secs": elapsed,
        "checks_performed": checks,
        "last_minimap_state": last_state,
        "tokens_used": 0,
        "killed_by_user": killed_by_user,
    }


# ---------------------------------------------------------------------------
# Tool 6: macro_list_presets
# ---------------------------------------------------------------------------

def tool_list_presets(args: Dict[str, Any], module_dir: Path, cfg: Dict[str, Any]) -> Dict[str, Any]:
    game_filter = str(args.get("game", "")).strip().lower()
    catalog = load_all_presets(module_dir)

    items: List[Dict[str, Any]] = []
    for name, spec in sorted(catalog.items()):
        game = str(spec.get("game", "general"))
        if game_filter and game.lower() != game_filter:
            continue
        items.append(
            {
                "name": name,
                "game": game,
                "file": spec.get("_file"),
                "description": spec.get("description", ""),
                "parameters": spec.get("parameters", {}),
                "step_count": len(spec.get("steps", [])),
            }
        )

    return {
        "status": "ok",
        "spoken": f"Encontrados {len(items)} presets de macro disponíveis.",
        "count": len(items),
        "presets": items,
    }


# ---------------------------------------------------------------------------
# CLI Entrypoint
# ---------------------------------------------------------------------------

TOOL_HANDLERS = {
    "macro_capture_grid": tool_capture_grid,
    "macro_execute_verified": tool_execute_verified,
    "macro_run_preset": tool_run_preset,
    "macro_save_preset": tool_save_preset,
    "macro_navigate_minimap": tool_navigate_minimap,
    "macro_list_presets": tool_list_presets,
}


def main() -> int:
    parser = argparse.ArgumentParser(description="S.A.G.E. Verified PC & 3D-Game Macro Engine")
    parser.add_argument("--tool", "--action", dest="tool", required=True, help="Tool name to execute")
    parser.add_argument("--args-json", dest="args_json", default=None, help="Optional JSON args override")
    ns = parser.parse_args()

    tool_name = ns.tool.strip()
    if tool_name not in TOOL_HANDLERS:
        err = {
            "status": "error",
            "spoken": f"Ferramenta de macro desconhecida: {tool_name}.",
            "error": f"Unknown tool '{tool_name}'. Valid: {sorted(TOOL_HANDLERS.keys())}",
        }
        print(json.dumps(err, ensure_ascii=False))
        return 1

    raw_args = ns.args_json if ns.args_json is not None else os.environ.get("SAGE_TOOL_ARGS", "{}")
    try:
        args = json.loads(raw_args) if raw_args and raw_args.strip() else {}
        if not isinstance(args, dict):
            raise ValueError("SAGE_TOOL_ARGS must decode to a JSON object.")
    except Exception as exc:
        err = {
            "status": "error",
            "spoken": "Argumentos JSON inválidos recebidos pela ferramenta de macro.",
            "error": str(exc),
        }
        print(json.dumps(err, ensure_ascii=False))
        return 1

    module_dir = get_module_dir()
    cfg = load_config(module_dir)

    try:
        result = TOOL_HANDLERS[tool_name](args, module_dir, cfg)
        print(json.dumps(result, ensure_ascii=False))
        return 0
    except Exception as exc:
        err = {
            "status": "error",
            "spoken": f"Erro ao executar {tool_name}: {exc}",
            "tool": tool_name,
            "error": str(exc),
        }
        print(json.dumps(err, ensure_ascii=False))
        return 1


if __name__ == "__main__":
    sys.exit(main())
