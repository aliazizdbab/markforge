use markforge_core::config::{
    default_models_dir, get_runtime_config, save_shared_mcp_config, set_runtime_config,
};
use markforge_core::mcp::http_server::{start_http_server, RunningHttpServer};
use markforge_core::mcp::tools::McpToolContext;
use markforge_core::ocr;
use markforge_core::pipeline::batch::JobManager;
use markforge_core::pipeline::convert_file_to_markdown;
use markforge_core::types::{AppRuntimeConfig, BatchJobRequest, ConvertSingleRequest, McpConfig, McpStatus};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use tokio::runtime::Runtime;

struct GlobalEngine {
    rt: Runtime,
    job_manager: JobManager,
    mcp_ctx: McpToolContext,
    mcp_server: Mutex<Option<RunningHttpServer>>,
}

static ENGINE: OnceLock<GlobalEngine> = OnceLock::new();

fn engine() -> &'static GlobalEngine {
    ENGINE.get_or_init(|| {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("Failed to create MarkForge Tokio runtime");
        let job_manager = JobManager::new();
        let cfg = markforge_core::config::load_shared_mcp_config();
        let mcp_ctx = McpToolContext::new(cfg, job_manager.clone());
        GlobalEngine {
            rt,
            job_manager,
            mcp_ctx,
            mcp_server: Mutex::new(None),
        }
    })
}

fn cstr_to_string(ptr: *const c_char) -> Result<String, String> {
    if ptr.is_null() {
        return Err("Null pointer argument".to_string());
    }
    unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .map(|s| s.to_string())
        .map_err(|e| format!("Invalid UTF-8 string: {}", e))
}

fn ok_json<T: Serialize>(data: &T) -> *mut c_char {
    let val = json!({ "ok": true, "data": data });
    into_c_ptr(&val.to_string())
}

fn err_json(msg: impl AsRef<str>) -> *mut c_char {
    let val = json!({ "ok": false, "error": msg.as_ref() });
    into_c_ptr(&val.to_string())
}

fn into_c_ptr(s: &str) -> *mut c_char {
    let clean = s.replace('\0', "");
    CString::new(clean)
        .unwrap_or_else(|_| CString::new("{\"ok\":false,\"error\":\"CString error\"}").unwrap())
        .into_raw()
}

#[no_mangle]
pub extern "C" fn markforge_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            let _ = CString::from_raw(ptr);
        }
    }
}

#[no_mangle]
pub extern "C" fn markforge_version() -> *mut c_char {
    ok_json(&markforge_core::VERSION)
}

#[no_mangle]
pub extern "C" fn markforge_init(config_json: *const c_char) -> *mut c_char {
    let raw = match cstr_to_string(config_json) {
        Ok(s) => s,
        Err(e) => return err_json(e),
    };
    let cfg: AppRuntimeConfig = match serde_json::from_str(&raw) {
        Ok(c) => c,
        Err(e) => return err_json(format!("Invalid AppRuntimeConfig JSON: {}", e)),
    };
    set_runtime_config(cfg);
    let _ = engine();
    ok_json(&get_runtime_config())
}

#[no_mangle]
pub extern "C" fn markforge_convert_file(req_json: *const c_char) -> *mut c_char {
    let raw = match cstr_to_string(req_json) {
        Ok(s) => s,
        Err(e) => return err_json(e),
    };
    let req: ConvertSingleRequest = match serde_json::from_str(&raw) {
        Ok(r) => r,
        Err(e) => return err_json(format!("Invalid ConvertSingleRequest: {}", e)),
    };

    let eng = engine();
    let res = eng.rt.block_on(async move {
        let in_path = Path::new(&req.input_path);
        let root_dir = req.root_input_dir.as_deref().map(Path::new);
        convert_file_to_markdown(in_path, root_dir, &req.options, true).await
    });

    match res {
        Ok(r) => ok_json(&r),
        Err(e) => err_json(e.to_string()),
    }
}

#[no_mangle]
pub extern "C" fn markforge_start_batch_job(req_json: *const c_char) -> *mut c_char {
    let raw = match cstr_to_string(req_json) {
        Ok(s) => s,
        Err(e) => return err_json(e),
    };
    let req: BatchJobRequest = match serde_json::from_str(&raw) {
        Ok(r) => r,
        Err(e) => return err_json(format!("Invalid BatchJobRequest: {}", e)),
    };

    let eng = engine();
    let _guard = eng.rt.enter();
    let state = eng.job_manager.start_batch_job(req);
    ok_json(&state)
}

#[no_mangle]
pub extern "C" fn markforge_get_job_status(job_id_ptr: *const c_char) -> *mut c_char {
    let job_id = match cstr_to_string(job_id_ptr) {
        Ok(s) => s,
        Err(e) => return err_json(e),
    };
    let eng = engine();
    match eng.job_manager.get_job(&job_id) {
        Some(j) => ok_json(&j),
        None => err_json(format!("Job not found: {}", job_id)),
    }
}

#[derive(Deserialize)]
struct ControlJobReq {
    job_id: String,
    action: String,
}

#[no_mangle]
pub extern "C" fn markforge_control_job(req_json: *const c_char) -> *mut c_char {
    let raw = match cstr_to_string(req_json) {
        Ok(s) => s,
        Err(e) => return err_json(e),
    };
    let req: ControlJobReq = match serde_json::from_str(&raw) {
        Ok(r) => r,
        Err(e) => return err_json(format!("Invalid ControlJobReq: {}", e)),
    };
    let ok = engine().job_manager.control_job(&req.job_id, &req.action);
    ok_json(&json!({ "controlled": ok }))
}

#[no_mangle]
pub extern "C" fn markforge_detect_local_ai() -> *mut c_char {
    let eng = engine();
    let res = eng.rt.block_on(ocr::local_ai::detect_local_providers());
    ok_json(&res)
}

#[no_mangle]
pub extern "C" fn markforge_get_engine_status() -> *mut c_char {
    let eng = engine();
    let status = eng
        .rt
        .block_on(markforge_core::get_engine_status(eng.job_manager.active_count()));
    ok_json(&status)
}

#[no_mangle]
pub extern "C" fn markforge_list_ocr_packs(models_dir_ptr: *const c_char) -> *mut c_char {
    let dir = cstr_to_string(models_dir_ptr)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_models_dir);
    let packs = ocr::models::list_ocr_packs(&dir);
    ok_json(&packs)
}

#[derive(Deserialize)]
struct OcrPackReq {
    pack_id: String,
    models_dir: Option<String>,
}

#[no_mangle]
pub extern "C" fn markforge_download_ocr_pack(req_json: *const c_char) -> *mut c_char {
    let raw = match cstr_to_string(req_json) {
        Ok(s) => s,
        Err(e) => return err_json(e),
    };
    let req: OcrPackReq = match serde_json::from_str(&raw) {
        Ok(r) => r,
        Err(e) => return err_json(format!("Invalid OcrPackReq: {}", e)),
    };
    let dir = req
        .models_dir
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_models_dir);
    let eng = engine();
    let res = eng
        .rt
        .block_on(ocr::models::download_ocr_pack(&req.pack_id, &dir));
    match res {
        Ok(info) => ok_json(&info),
        Err(e) => err_json(e.to_string()),
    }
}

#[no_mangle]
pub extern "C" fn markforge_delete_ocr_pack(req_json: *const c_char) -> *mut c_char {
    let raw = match cstr_to_string(req_json) {
        Ok(s) => s,
        Err(e) => return err_json(e),
    };
    let req: OcrPackReq = match serde_json::from_str(&raw) {
        Ok(r) => r,
        Err(e) => return err_json(format!("Invalid OcrPackReq: {}", e)),
    };
    let dir = req
        .models_dir
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_models_dir);
    match ocr::models::delete_ocr_pack(&req.pack_id, &dir) {
        Ok(_) => ok_json(&json!({ "deleted": req.pack_id })),
        Err(e) => err_json(e.to_string()),
    }
}

#[no_mangle]
pub extern "C" fn markforge_start_mcp_server(config_json: *const c_char) -> *mut c_char {
    let raw = match cstr_to_string(config_json) {
        Ok(s) => s,
        Err(e) => return err_json(e),
    };
    let cfg: McpConfig = match serde_json::from_str(&raw) {
        Ok(c) => c,
        Err(e) => return err_json(format!("Invalid McpConfig: {}", e)),
    };

    let eng = engine();
    let _ = save_shared_mcp_config(&cfg, None);
    eng.mcp_ctx.update_config(cfg);

    // Stop any existing server first
    {
        let mut guard = eng.mcp_server.lock().unwrap();
        if let Some(old) = guard.take() {
            old.stop();
        }
    }

    let res = eng.rt.block_on(start_http_server(eng.mcp_ctx.clone()));
    match res {
        Ok(srv) => {
            let status = srv.status();
            let mut guard = eng.mcp_server.lock().unwrap();
            *guard = Some(srv);
            ok_json(&status)
        }
        Err(e) => err_json(e.to_string()),
    }
}

#[no_mangle]
pub extern "C" fn markforge_update_mcp_config(config_json: *const c_char) -> *mut c_char {
    let raw = match cstr_to_string(config_json) {
        Ok(s) => s,
        Err(e) => return err_json(e),
    };
    let cfg: McpConfig = match serde_json::from_str(&raw) {
        Ok(c) => c,
        Err(e) => return err_json(format!("Invalid McpConfig: {}", e)),
    };
    let eng = engine();
    let _ = save_shared_mcp_config(&cfg, None);
    eng.mcp_ctx.update_config(cfg);
    ok_json(&Value::Bool(true))
}

#[no_mangle]
pub extern "C" fn markforge_stop_mcp_server() -> *mut c_char {
    let eng = engine();
    let mut guard = eng.mcp_server.lock().unwrap();
    if let Some(srv) = guard.take() {
        srv.stop();
    }
    ok_json(&McpStatus {
        running: false,
        host: "127.0.0.1".to_string(),
        port: 0,
        endpoint_mcp: String::new(),
        endpoint_sse: String::new(),
        auth_enabled: false,
        active_requests: 0,
        total_requests: 0,
    })
}

#[no_mangle]
pub extern "C" fn markforge_get_mcp_status() -> *mut c_char {
    let eng = engine();
    let guard = eng.mcp_server.lock().unwrap();
    let status = if let Some(srv) = guard.as_ref() {
        srv.status()
    } else {
        let cfg = eng.mcp_ctx.get_config();
        McpStatus {
            running: false,
            host: cfg.host,
            port: cfg.port,
            endpoint_mcp: String::new(),
            endpoint_sse: String::new(),
            auth_enabled: cfg.require_auth,
            active_requests: 0,
            total_requests: 0,
        }
    };
    ok_json(&status)
}

#[no_mangle]
pub extern "C" fn markforge_get_mcp_logs() -> *mut c_char {
    let eng = engine();
    let logs = eng.mcp_ctx.get_logs();
    ok_json(&logs)
}
