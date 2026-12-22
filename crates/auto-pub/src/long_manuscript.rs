//! PLAN-011 V-03 native real-manuscript acceptance stage (explicit perf lane).
//! Identical harness module is compiled into baseline and candidate binaries.

use super::*;
use std::sync::atomic::{AtomicBool, AtomicU64};

struct PeakSampler {
    stop: AtomicBool,
    app_kib: AtomicU64,
    tree_kib: AtomicU64,
    samples: AtomicU64,
}

fn sha256_text(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn page_tag(s: &Shared, page: u32) -> Option<String> {
    s.page_tags.iter().find(|(n, _)| *n == page).map(|(_, t)| t.clone())
}

fn settled_pdf_hash(s: &Shared, revision: u64) -> Value {
    s.events.iter().rev()
        .find(|e| e["kind"] == "layout.settled" && e["data"]["revision"].as_u64() == Some(revision))
        .map(|e| e["data"]["pdfHash"].clone()).unwrap_or(Value::Null)
}

fn cache_ok(pw: &Value) -> Value {
    if pw.is_null() { return Value::Null; }
    let Some(vis) = pw["visible"].as_array() else { return json!(false) };
    let Some(want) = pw["wanted"].as_array() else { return json!(false) };
    let Some(cached) = pw["cached"].as_array() else { return json!(false) };
    if vis.is_empty() { return json!(false); }
    let nums: Vec<u64> = vis.iter().filter_map(|v| v.as_u64()).collect();
    let Some(first) = nums.iter().min().copied() else { return json!(false) };
    let Some(last) = nums.iter().max().copied() else { return json!(false) };
    let total = pw["total"].as_u64().unwrap_or(last);
    let lo = first.saturating_sub(1).max(1);
    let hi = last.saturating_add(1).min(total);
    let inside = |arr: &[Value]| arr.iter().filter_map(|v| v.as_u64()).all(|n| n >= lo && n <= hi);
    json!(inside(want) && inside(cached))
}

fn marker_position(state: &Value, text: &str, marker: &str) -> Option<(u32, f32)> {
    let pos = text.find(marker)?;
    let line0 = text[..pos].bytes().filter(|b| *b == b'\n').count() as u64;
    let headings = state["outline"]["headings"].as_array()?;
    let h = headings.iter().rev().find(|h| h["line"].as_u64().unwrap_or(u64::MAX) <= line0)?;
    let hid = h["id"].as_str()?;
    let origin = state["origins"].as_array()?.iter().find(|o| o["node"] == json!(hid))?;
    Some((origin["page"].as_u64()? as u32, origin["y"].as_f64().unwrap_or(0.0) as f32))
}

fn pdf_report(path: &Path) -> (Value, String, u64, String) {
    let geom = pdf_columns(path);
    let pages = geom["pages"].as_array().cloned().unwrap_or_default();
    let text: String = pages.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("").chars()
        .filter(|c| !c.is_whitespace()).collect();
    let count = pages.len() as u64;
    (geom["sha256"].clone(), sha256_file(path).unwrap_or_default(), count, text)
}

fn export_checked(ctx: &Ctx, thread: u32, target: &Path, display_rev: u64, expected_pages: u64, present: &[&str], absent: &[&str]) -> Value {
    let written = export_pdf(ctx, thread, target);
    ctx.command(Cmd::ExportClose);
    wait(&ctx.shared, |s| s.state["export"].is_null(), 5000);
    let preview_hash = get(&ctx.shared, |s| settled_pdf_hash(&s, display_rev));
    let (geom_sha, file_sha, pages, text) = pdf_report(target);
    let present_ok = present.iter().all(|m| text.contains(*m));
    let absent_ok = absent.iter().all(|m| !text.contains(*m));
    let w = written.unwrap_or(Value::Null);
    let ok = w["ok"] == json!(true)
        && w["sha256"] == json!(file_sha) && w["sha256"] == preview_hash
        && geom_sha == json!(file_sha) && pages == expected_pages && present_ok && absent_ok;
    json!({ "ok": ok, "written": w, "previewPdfHash": preview_hash, "fileSha256": file_sha,
        "pages": pages, "presentOk": present_ok, "absentOk": absent_ok })
}

fn fail_early(ctx: &Ctx, reason: &str, detail: Value) {
    let sidecar = get(&ctx.shared, |sh| sh.sidecar_pid);
    let v = json!({ "pass": false, "failReason": reason, "sidecarPid": sidecar, "pid": std::process::id(), "detail": detail });
    if let Ok(bytes) = serde_json::to_vec_pretty(&v) { let _ = std::fs::write(ctx.out.join("long-result.json"), bytes); }
    ctx.abort(reason);
}

pub fn run(ctx: &Ctx) {
    age_host::LONG_FRAME_EVIDENCE.store(true, Ordering::Relaxed);
    let Some(path) = std::env::var_os("AUTOPUB_LONG_FILE").map(PathBuf::from) else { return fail_early(ctx, "long-manuscript stage needs AUTOPUB_LONG_FILE", Value::Null); };
    let original = std::fs::read_to_string(&path).unwrap_or_default();
    let manifest: Value = std::fs::read_to_string(path.with_file_name("reader.json")).ok()
        .and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
    let edits: Vec<(String, String)> = manifest["edits"].as_array().map(|arr| arr.iter()
        .filter_map(|e| Some((e["before"].as_str()?.to_string(), e["after"].as_str()?.to_string()))).collect()).unwrap_or_default();
    if original.is_empty() || edits.len() != 3 {
        return fail_early(ctx, "fixture or manifest missing", Value::Null);
    }
    let input_hash_ok = manifest["source"]["sha256"].as_str() == Some(sha256_text(&original).as_str());
    let work_path = ctx.out.join("manuscript.ad");
    if std::fs::write(&work_path, &original).is_err() { return fail_early(ctx, "write manuscript work copy", Value::Null); }

    let sampler = Arc::new(PeakSampler {
        stop: AtomicBool::new(false), app_kib: AtomicU64::new(0), tree_kib: AtomicU64::new(0), samples: AtomicU64::new(0),
    });
    let sampler_thread = {
        let s = Arc::clone(&ctx.shared);
        let sampler = Arc::clone(&sampler);
        let me = std::process::id();
        std::thread::spawn(move || {
            while !sampler.stop.load(Ordering::Relaxed) {
                let app = working_set_kib(me).unwrap_or(0);
                let sidecar = get(&s, |sh| sh.sidecar_pid);
                let mut tree = app;
                if sidecar != 0 {
                    for child in children(sidecar) {
                        if let Some(pid) = child.rsplit(':').next().and_then(|p| p.parse::<u32>().ok()) {
                            tree += working_set_kib(pid).unwrap_or(0);
                        }
                    }
                    tree += working_set_kib(sidecar).unwrap_or(0);
                }
                sampler.app_kib.fetch_max(app, Ordering::Relaxed);
                sampler.tree_kib.fetch_max(tree, Ordering::Relaxed);
                sampler.samples.fetch_add(1, Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(1500));
            }
        })
    };

    let t_open = Instant::now();
    let settled_before = count(&ctx.shared, "layout.settled");
    let ev_before = get(&ctx.shared, |s| s.events.len());
    ctx.command(Cmd::Open(work_path.clone()));
    let mut settled_ms = None;
    let mut first_image_ms = None;
    let mut visible_ready_ms = None;
    let mut first_native_frame_ms = None;
    let mut frame_scan_from = ev_before;
    let deadline = Instant::now() + Duration::from_millis(600_000);
    let mut display_rev = 0u64;
    while Instant::now() < deadline {
        let (sr_done, img, vis_ready, disp_current) = get(&ctx.shared, |s| {
            let sr = s.events[ev_before.min(s.events.len())..].iter()
                .any(|e| e["kind"] == "layout.settled" && matches!(e["data"]["status"].as_str(), Some("Success") | Some("Warning")))
                && s.events.iter().filter(|e| e["kind"] == "layout.settled").count() > settled_before;
            (sr, !s.page_tags.is_empty(), s.pages_loaded && Ctx::settled(s), s.state["displayIsCurrent"] == json!(true))
        });
        if sr_done && settled_ms.is_none() && disp_current {
            settled_ms = Some(t_open.elapsed().as_secs_f64() * 1000.0);
            display_rev = get(&ctx.shared, |s| s.state["displayRevision"].as_u64().or_else(|| s.display_revision).unwrap_or(0));
        }
        if img && disp_current && first_image_ms.is_none() {
            first_image_ms = Some(t_open.elapsed().as_secs_f64() * 1000.0);
            frame_scan_from = get(&ctx.shared, |s| s.events.len());
        }
        if sr_done && vis_ready && disp_current && visible_ready_ms.is_none() {
            visible_ready_ms = Some(t_open.elapsed().as_secs_f64() * 1000.0);
        }
        if first_image_ms.is_some() && first_native_frame_ms.is_none() {
            let has_frame = get(&ctx.shared, |s| s.events[frame_scan_from.min(s.events.len())..].iter().any(|e| {
                e["kind"] == "age.frame" && e["data"]["presentedFrames"].as_u64().unwrap_or(0) >= 1
                    && e["data"]["targetPngSha256"].as_str().map(|v| !v.is_empty()).unwrap_or(false)
            }));
            if has_frame { first_native_frame_ms = Some(t_open.elapsed().as_secs_f64() * 1000.0); }
        }
        if settled_ms.is_some() && first_image_ms.is_some() && visible_ready_ms.is_some()
            && (first_native_frame_ms.is_some() || !age_host::is_active()) {
            break;
        }
        if let Some(idx) = ctx.notice_choice("丢弃草稿") { ctx.command(Cmd::Notice(idx)); }
        std::thread::sleep(Duration::from_millis(30));
    }
    let Some(settled_ms) = settled_ms else {
        sampler.stop.store(true, Ordering::Relaxed);
        let _ = sampler_thread.join();
        return fail_early(ctx, "long-manuscript initial layout timeout", Value::Null);
    };
    if first_native_frame_ms.is_none() && age_host::is_active() {
        sampler.stop.store(true, Ordering::Relaxed);
        let _ = sampler_thread.join();
        return fail_early(ctx, "long-manuscript first native page frame timeout", Value::Null);
    }
    let display_rev = get(&ctx.shared, |s| s.display_revision.unwrap_or(display_rev));
    let total_pages = last(&ctx.shared, "layout.settled").map(|v| v["pages"].as_u64().unwrap_or(0)).unwrap_or(0);
    let initial_pdf_hash = last(&ctx.shared, "layout.settled").map(|v| v["pdfHash"].clone()).unwrap_or(Value::Null);
    let initial_pw = get(&ctx.shared, |s| s.state["pageWindow"].clone());
    let engine = get(&ctx.shared, |s| s.state["engine"].clone());
    let auto_sha = get(&ctx.shared, |s| s.state["autoIdentity"]["sha256"].clone());
    let visual_at_open = get(&ctx.shared, |s| s.state["visual"].is_object());
    let client = get(&ctx.shared, |s| s.client);
    let dpi = get(&ctx.shared, |s| s.dpi);
    ctx.shot("long-open.png");

    let do_jump = |target: u32| -> Value {
        let t0 = Instant::now();
        ctx.command(Cmd::Reveal(target, 0.));
        let ok = wait(&ctx.shared, |s| {
            s.state["scroll"]["target"].is_null() && s.state["displayIsCurrent"] == json!(true)
                && s.pages_loaded && page_tag(s, target).is_some()
                && (s.state["pageWindow"]["visible"].as_array().map(|v| v.iter().any(|n| n.as_u64() == Some(target as u64))).unwrap_or(true))
                && s.state["ui"]["pageIndex"].as_u64() == Some(target as u64)
        }, 120_000);
        let jump_ms = t0.elapsed().as_secs_f64() * 1000.0;
        std::thread::sleep(Duration::from_millis(600));
        let pw = get(&ctx.shared, |s| s.state["pageWindow"].clone());
        json!({ "target": target, "ok": ok, "ms": jump_ms,
            "pageIndex": get(&ctx.shared, |s| s.state["ui"]["pageIndex"].clone()), "pageWindow": pw, "cacheOk": cache_ok(&pw) })
    };
    let mid_target = ((total_pages / 2).max(2)) as u32;
    let jump_mid = do_jump(mid_target);
    let jump_last = do_jump(total_pages as u32);

    let z0 = get(&ctx.shared, |s| s.state["zoom"].as_f64().unwrap_or(1.0));
    let ticks0 = get(&ctx.shared, |s| s.ticks);
    let t_zoom = Instant::now();
    ctx.command(Cmd::Zoom(1.2));
    let zoom_in_ok = wait(&ctx.shared, move |s| {
        s.state["zoom"].as_f64().map(|z| (z - z0).abs() > 1e-4).unwrap_or(false) && s.ticks >= ticks0 + 3
    }, 30_000);
    let zoom_in_ms = t_zoom.elapsed().as_secs_f64() * 1000.0;
    let z1 = get(&ctx.shared, |s| s.state["zoom"].as_f64().unwrap_or(z0 * 1.2));
    let ticks1 = get(&ctx.shared, |s| s.ticks);
    let t_zr = Instant::now();
    ctx.command(Cmd::Zoom(z0 as f32));
    let zoom_restore_ok = wait(&ctx.shared, move |s| {
        s.state["zoom"].as_f64().map(|z| (z - z0).abs() < 1e-3).unwrap_or(false) && s.ticks >= ticks1 + 3
    }, 30_000);
    let zoom_restore_ms = t_zr.elapsed().as_secs_f64() * 1000.0;

    let hwnd = get(&ctx.shared, |s| s.hwnd.unwrap_or(0));
    let thread = wininput::thread_of(hwnd);
    let mut current_text = original.clone();
    let mut hot_edits = Vec::new();
    for (before, after) in &edits {
        if current_text.matches(before.as_str()).count() != 1 || current_text.contains(after.as_str()) {
            sampler.stop.store(true, Ordering::Relaxed);
            let _ = sampler_thread.join();
            return fail_early(ctx, "long-manuscript edit marker not unique", Value::Null);
        }
        let state_now = get(&ctx.shared, |s| s.state.clone());
        let Some((edit_page, edit_y)) = marker_position(&state_now, &current_text, before) else {
            sampler.stop.store(true, Ordering::Relaxed);
            let _ = sampler_thread.join();
            return fail_early(ctx, "long-manuscript marker origin page not found", Value::Null);
        };
        ctx.command(Cmd::Reveal(edit_page, edit_y));
        if !wait(&ctx.shared, move |s| {
            s.state["scroll"]["target"].is_null() && s.pages_loaded && s.state["displayIsCurrent"] == json!(true)
                && page_tag(s, edit_page).is_some()
        }, 90_000) {
            sampler.stop.store(true, Ordering::Relaxed);
            let _ = sampler_thread.join();
            return fail_early(ctx, "long-manuscript marker page reveal timeout", Value::Null);
        }
        std::thread::sleep(Duration::from_millis(300));
        let prev_tag = get(&ctx.shared, |s| page_tag(s, edit_page));
        let prev_rev = get(&ctx.shared, |s| s.state["layoutRevision"].as_u64().unwrap_or(0));
        let next_text = current_text.replacen(before.as_str(), after.as_str(), 1);
        let t_edit = Instant::now();
        ctx.command(Cmd::SetText(next_text.clone()));
        let ed_deadline = Instant::now() + Duration::from_millis(420_000);
        let mut layout_ms = None;
        let mut ready_ms = None;
        while Instant::now() < ed_deadline {
            let (cur_rev, disp_cur, settled, loaded) = get(&ctx.shared, |s| (
                s.state["layoutRevision"].as_u64().unwrap_or(0), s.state["displayIsCurrent"] == json!(true),
                Ctx::settled(s), s.pages_loaded));
            if cur_rev > prev_rev && disp_cur && settled {
                if layout_ms.is_none() { layout_ms = Some(t_edit.elapsed().as_secs_f64() * 1000.0); }
                if loaded { ready_ms = Some(t_edit.elapsed().as_secs_f64() * 1000.0); break; }
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        if ready_ms.is_none() {
            sampler.stop.store(true, Ordering::Relaxed);
            let _ = sampler_thread.join();
            return fail_early(ctx, "long-manuscript hot edit timeout", json!({ "before": before, "prevRev": prev_rev, "layoutMs": layout_ms }));
        }
        let ms = ready_ms.unwrap_or(0.0);
        let new_rev = get(&ctx.shared, |s| s.state["layoutRevision"].as_u64().unwrap_or(0));
        let new_tag = get(&ctx.shared, |s| page_tag(s, edit_page));
        let text_applied = get(&ctx.shared, |s| s.editor_text.contains(after.as_str()));
        current_text = next_text;
        hot_edits.push(json!({ "before": before, "after": after, "page": edit_page, "ok": text_applied,
            "ms": ms, "layoutMs": layout_ms, "displayRevision": new_rev, "pageTagChanged": new_tag != prev_tag,
            "pdfHash": get(&ctx.shared, |s| settled_pdf_hash(&s, new_rev)) }));
    }

    let edited_rev = get(&ctx.shared, |s| s.state["layoutRevision"].as_u64().unwrap_or(0));
    let edited_export = export_checked(ctx, thread, &ctx.out.join("edited.pdf"), edited_rev, total_pages,
        &edits.iter().map(|(_, a)| a.as_str()).collect::<Vec<_>>(), &edits.iter().map(|(b, _)| b.as_str()).collect::<Vec<_>>());

    let original_cmp = original.clone();
    let t_restore = Instant::now();
    let restore_base_rev = get(&ctx.shared, |s| s.state["layoutRevision"].as_u64().unwrap_or(0));
    ctx.command(Cmd::SetText(original.clone()));
    let restore_ok = wait(&ctx.shared, move |s| {
        s.state["layoutRevision"].as_u64().unwrap_or(0) > restore_base_rev
            && s.state["displayIsCurrent"] == json!(true) && s.pages_loaded && Ctx::settled(s)
            && normalized(&s.editor_text) == normalized(&original_cmp)
    }, 360_000);
    let restore_ms = t_restore.elapsed().as_secs_f64() * 1000.0;
    let restored_rev = get(&ctx.shared, |s| s.state["layoutRevision"].as_u64().unwrap_or(0));
    std::thread::sleep(Duration::from_millis(1000));
    let stable_pw = get(&ctx.shared, |s| s.state["pageWindow"].clone());
    let restored_export = export_checked(ctx, thread, &ctx.out.join("restored.pdf"), restored_rev, total_pages,
        &edits.iter().map(|(b, _)| b.as_str()).collect::<Vec<_>>(), &edits.iter().map(|(_, a)| a.as_str()).collect::<Vec<_>>());

    sampler.stop.store(true, Ordering::Relaxed);
    let _ = sampler_thread.join();
    let sidecar_pid = get(&ctx.shared, |s| s.sidecar_pid);
    let cache_values = [cache_ok(&initial_pw), jump_mid["cacheOk"].clone(), jump_last["cacheOk"].clone(),
        cache_ok(&stable_pw)].into_iter().collect::<Vec<_>>();
    let cache_bounded = if cache_values.iter().all(|v| v.is_null()) { Value::Null }
        else { json!(cache_values.iter().all(|v| *v == json!(true))) };
    let result = json!({
        "pass": input_hash_ok && total_pages >= 30 && total_pages <= 50 && engine == json!("ace")
            && restore_ok && edited_export["ok"] == json!(true) && restored_export["ok"] == json!(true)
            && hot_edits.iter().all(|e| e["ok"] == json!(true))
            && jump_mid["ok"] == json!(true) && jump_last["ok"] == json!(true)
            && zoom_in_ok && zoom_restore_ok && cache_bounded != json!(false),
        "inputHashOk": input_hash_ok, "sourceSha256": sha256_text(&original),
        "totalPages": total_pages, "engine": engine, "autoSha256": auto_sha, "autoIdentity": get(&ctx.shared, |s| s.state["autoIdentity"].clone()),
        "visualAtOpen": visual_at_open, "client": [client.0, client.1], "dpi": dpi,
        "settledMs": settled_ms, "firstPageImageMs": first_image_ms, "visibleReadyMs": visible_ready_ms,
        "firstNativeFrameMs": first_native_frame_ms, "initialPdfHash": initial_pdf_hash,
        "jumpMid": jump_mid, "jumpLast": jump_last,
        "zoomInMs": zoom_in_ms, "zoomInOk": zoom_in_ok, "zoomRestoredTarget": z0, "zoomAfterIn": z1, "zoomRestoreMs": zoom_restore_ms, "zoomRestoreOk": zoom_restore_ok,
        "hotEdits": hot_edits, "editedExport": edited_export, "restoreMs": restore_ms, "restoreOk": restore_ok,
        "restoredExport": restored_export, "initialPageWindow": initial_pw, "stablePageWindow": stable_pw,
        "cacheBounded": cache_bounded, "appPeakKiB": sampler.app_kib.load(Ordering::Relaxed),
        "treePeakKiB": sampler.tree_kib.load(Ordering::Relaxed), "memorySamples": sampler.samples.load(Ordering::Relaxed),
        "sidecarPid": sidecar_pid, "pid": std::process::id(), "backend": active_backend_name(),
    });
    ctx.log("long.result", result.clone());
    if let Ok(bytes) = serde_json::to_vec_pretty(&result) { let _ = std::fs::write(ctx.out.join("long-result.json"), bytes); }
    ctx.command(Cmd::Exit);
}
