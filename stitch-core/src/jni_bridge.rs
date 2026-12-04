use std::path::Path;

use jni::objects::{JByteBuffer, JClass, JIntArray, JString};
use jni::sys::{jint, jlong};
use jni::JNIEnv;

use crate::frame::CropInsets;
use crate::session::StitchSession;

#[no_mangle]
pub extern "system" fn Java_com_wellorbetter_longscreenshot_core_NativeStitcher_nativeCreate(
    _env: JNIEnv,
    _class: JClass,
    crop_top: jint,
    crop_bottom: jint,
    crop_left: jint,
    crop_right: jint,
) -> jlong {
    let insets = CropInsets {
        top: crop_top.max(0) as usize,
        bottom: crop_bottom.max(0) as usize,
        left: crop_left.max(0) as usize,
        right: crop_right.max(0) as usize,
    };
    Box::into_raw(Box::new(StitchSession::new(insets))) as jlong
}

/// Pushes an RGBA8888 DirectByteBuffer frame into the session.
/// Writes `[status, direction, frameCount, totalWidth, totalHeight]` into `outReport`.
#[no_mangle]
pub extern "system" fn Java_com_wellorbetter_longscreenshot_core_NativeStitcher_nativePushFrame(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
    buffer: JByteBuffer,
    width: jint,
    height: jint,
    row_stride: jint,
    out_report: JIntArray,
) -> jint {
    if handle == 0 || width <= 0 || height <= 0 || row_stride <= 0 {
        return -1;
    }
    let ptr = match env.get_direct_buffer_address(&buffer) {
        Ok(p) => p,
        Err(_) => return -1,
    };
    let cap = match env.get_direct_buffer_capacity(&buffer) {
        Ok(c) => c,
        Err(_) => return -1,
    };
    let rgba = unsafe { std::slice::from_raw_parts(ptr, cap) };
    let session = unsafe { &mut *(handle as *mut StitchSession) };
    let report = session.push_rgba(rgba, width as usize, height as usize, row_stride as usize);

    let arr = [
        report.status as jint,
        report.direction as jint,
        report.frame_count as jint,
        report.total_width as jint,
        report.total_height as jint,
    ];
    let _ = env.set_int_array_region(&out_report, 0, &arr);
    report.status as jint
}

/// Finishes the session, streaming the PNG to `outPath` and optional thumbnail to `thumbPath`.
/// Writes `[ok(1/0), width, height, frameCount]` into `outResult`.
#[no_mangle]
pub extern "system" fn Java_com_wellorbetter_longscreenshot_core_NativeStitcher_nativeFinish(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    out_path: JString,
    thumb_path: JString,
    out_result: JIntArray,
) -> jint {
    if handle == 0 {
        return 0;
    }
    let out_str: String = match env.get_string(&out_path) {
        Ok(s) => s.into(),
        Err(_) => return 0,
    };
    let thumb_opt: Option<String> = if thumb_path.is_null() {
        None
    } else {
        env.get_string(&thumb_path).ok().map(Into::into).filter(|s: &String| !s.is_empty())
    };

    let session = unsafe { &mut *(handle as *mut StitchSession) };
    match session.finish(Path::new(&out_str), thumb_opt.as_deref().map(Path::new)) {
        Ok(res) => {
            let arr = [1, res.width as jint, res.height as jint, res.frame_count as jint];
            let _ = env.set_int_array_region(&out_result, 0, &arr);
            1
        }
        Err(_) => {
            let arr = [0, 0, 0, 0];
            let _ = env.set_int_array_region(&out_result, 0, &arr);
            0
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_wellorbetter_longscreenshot_core_NativeStitcher_nativeDestroy(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    if handle != 0 {
        unsafe {
            drop(Box::from_raw(handle as *mut StitchSession));
        }
    }
}
