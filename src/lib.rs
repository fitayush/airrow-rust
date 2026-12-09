use adblock::{
    lists::{FilterSet, ParseOptions},
    request::Request,
    Engine,
};
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jint, jstring, JNI_FALSE, JNI_TRUE};
use jni::JNIEnv;
use std::fs;
use std::path::Path;
use std::ptr;
use std::sync::{OnceLock, RwLock};

static ENGINE: OnceLock<RwLock<Option<Engine>>> = OnceLock::new();

fn engine_lock() -> &'static RwLock<Option<Engine>> {
    ENGINE.get_or_init(|| RwLock::new(None))
}

fn get_jstring(env: &mut JNIEnv, input: &JString) -> String {
    if input.is_null() {
        return String::new();
    }
    env.get_string(input)
        .map(|s| s.into())
        .unwrap_or_default()
}

fn to_jstring(env: &JNIEnv, text: &str) -> jstring {
    env.new_string(text)
        .map(|s| s.into_raw())
        .unwrap_or(ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_com_aiyush_browser_RustAdBlockBridge_nativePing<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jstring {
    to_jstring(&env, "adblock-rust 0.13.6 arm64 OK")
}

#[no_mangle]
pub extern "system" fn Java_com_aiyush_browser_RustAdBlockBridge_nativeCompileRules<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    raw_rules: JString<'local>,
    out_dat_path: JString<'local>,
) -> jint {
    let rules_text = get_jstring(&mut env, &raw_rules);
    if rules_text.is_empty() {
        return 0;
    }
    let dat_path = get_jstring(&mut env, &out_dat_path);

    let mut filter_set = FilterSet::new(false);
    filter_set.add_filter_list(&rules_text, ParseOptions::default());
    let new_engine = Engine::new_with_filter_set(filter_set);

    if !dat_path.is_empty() {
        let bytes = new_engine.serialize();
        let tmp_path = format!("{dat_path}.tmp");
        if fs::write(&tmp_path, &bytes).is_ok() {
            let _ = fs::rename(&tmp_path, Path::new(&dat_path));
        }
    }

    if let Ok(mut guard) = engine_lock().write() {
        *guard = Some(new_engine);
        1
    } else {
        0
    }
}

#[no_mangle]
pub extern "system" fn Java_com_aiyush_browser_RustAdBlockBridge_nativeLoadDat<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    dat_path: JString<'local>,
) -> jint {
    let path_str = get_jstring(&mut env, &dat_path);
    if path_str.is_empty() {
        return 0;
    }
    let bytes = match fs::read(&path_str) {
        Ok(b) if !b.is_empty() => b,
        _ => return 0,
    };

    let mut new_engine = Engine::default();
    if new_engine.deserialize(&bytes).is_err() {
        return 0;
    }

    if let Ok(mut guard) = engine_lock().write() {
        *guard = Some(new_engine);
        1
    } else {
        0
    }
}

#[no_mangle]
pub extern "system" fn Java_com_aiyush_browser_RustAdBlockBridge_nativeShouldBlock<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    url: JString<'local>,
    source_url: JString<'local>,
    request_type: JString<'local>,
) -> jboolean {
    let url_str = get_jstring(&mut env, &url);
    if url_str.is_empty() {
        return JNI_FALSE;
    }
    let src_str = get_jstring(&mut env, &source_url);
    let rtype_str = get_jstring(&mut env, &request_type);
    let effective_type = if rtype_str.is_empty() {
        "other"
    } else {
        rtype_str.as_str()
    };

    let req = match Request::new(&url_str, &src_str, effective_type, "") {
        Ok(r) => r,
        Err(_) => return JNI_FALSE,
    };

    if let Ok(guard) = engine_lock().read() {
        if let Some(engine) = guard.as_ref() {
            if engine.check_network_request(&req).should_block() {
                return JNI_TRUE;
            }
        }
    }
    JNI_FALSE
}

#[no_mangle]
pub extern "system" fn Java_com_aiyush_browser_RustAdBlockBridge_nativeGetCosmeticCss<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    page_url: JString<'local>,
) -> jstring {
    let url_str = get_jstring(&mut env, &page_url);
    if url_str.is_empty() {
        return to_jstring(&env, "");
    }

    let mut css = String::new();
    if let Ok(guard) = engine_lock().read() {
        if let Some(engine) = guard.as_ref() {
            let res = engine.url_cosmetic_resources(&url_str);
            if !res.hide_selectors.is_empty() {
                let mut first = true;
                for sel in res.hide_selectors.iter().take(250) {
                    let s = sel.trim();
                    if s.is_empty() {
                        continue;
                    }
                    if !first {
                        css.push(',');
                    }
                    css.push_str(s);
                    first = false;
                }
                if !css.is_empty() {
                    css.push_str("{display:none!important;visibility:hidden!important;}");
                }
            }
        }
    }

    to_jstring(&env, &css)
  }
