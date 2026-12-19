//! 맥 접근성 손 FFI(ApplicationServices·CoreFoundation 프레임워크 · 새 크레이트 0). 읽기·끼워 넣기·메뉴 누름(실행기 고정 단계)만.
//! 모든 호출에 시한(`AXUIElementSetMessagingTimeout` 0.5초) — 못 읽으면 None/Err = 실행 0 쪽.
#![allow(non_upper_case_globals, non_snake_case)]
use std::ffi::c_void;

type CFTypeRef = *const c_void;
type CFIndex = isize;
type AXError = i32;
const UTF8: u32 = 0x0800_0100;
const AX_VALUE_CFRANGE: u32 = 4;
const CF_NUMBER_SINT64: i32 = 4;
pub const TIMEOUT_S: f32 = 0.5;

#[repr(C)]
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct CFRange {
    pub location: CFIndex,
    pub length: CFIndex,
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
    fn AXUIElementCopyAttributeValue(e: CFTypeRef, a: CFTypeRef, out: *mut CFTypeRef) -> AXError;
    fn AXUIElementSetAttributeValue(e: CFTypeRef, a: CFTypeRef, v: CFTypeRef) -> AXError;
    fn AXUIElementIsAttributeSettable(e: CFTypeRef, a: CFTypeRef, out: *mut u8) -> AXError;
    fn AXUIElementPerformAction(e: CFTypeRef, a: CFTypeRef) -> AXError;
    fn AXUIElementSetMessagingTimeout(e: CFTypeRef, t: f32) -> AXError;
    fn AXValueGetValue(v: CFTypeRef, ty: u32, out: *mut c_void) -> u8;
    fn _AXUIElementGetWindow(e: CFTypeRef, id: *mut u32) -> AXError;
    fn AXValueCreate(ty: u32, p: *const c_void) -> CFTypeRef;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFStringCreateWithBytes(al: CFTypeRef, b: *const u8, n: CFIndex, enc: u32, ext: u8) -> CFTypeRef;
    fn CFStringGetLength(s: CFTypeRef) -> CFIndex;
    fn CFStringGetMaximumSizeForEncoding(n: CFIndex, enc: u32) -> CFIndex;
    fn CFStringGetCString(s: CFTypeRef, buf: *mut u8, size: CFIndex, enc: u32) -> u8;
    fn CFGetTypeID(t: CFTypeRef) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFArrayGetTypeID() -> usize;
    fn CFBooleanGetTypeID() -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFArrayGetCount(a: CFTypeRef) -> CFIndex;
    fn CFArrayGetValueAtIndex(a: CFTypeRef, i: CFIndex) -> CFTypeRef;
    fn CFBooleanGetValue(b: CFTypeRef) -> u8;
    fn CFNumberGetValue(n: CFTypeRef, ty: i32, out: *mut c_void) -> u8;
    fn CFRetain(t: CFTypeRef) -> CFTypeRef;
    fn CFRelease(t: CFTypeRef);
}

/// 소유한 CF 값(놓을 때 CFRelease).
struct Cf(CFTypeRef);
impl Drop for Cf {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) }
        }
    }
}
fn cfstr(s: &str) -> Cf {
    Cf(unsafe { CFStringCreateWithBytes(std::ptr::null(), s.as_ptr(), s.len() as CFIndex, UTF8, 0) })
}
fn to_string(v: CFTypeRef) -> Option<String> {
    unsafe {
        if v.is_null() || CFGetTypeID(v) != CFStringGetTypeID() {
            return None;
        }
        let n = CFStringGetMaximumSizeForEncoding(CFStringGetLength(v), UTF8) + 1;
        let mut buf = vec![0u8; n as usize];
        if CFStringGetCString(v, buf.as_mut_ptr(), n, UTF8) == 0 {
            return None;
        }
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        String::from_utf8(buf[..end].to_vec()).ok()
    }
}

pub fn trusted() -> bool {
    unsafe { AXIsProcessTrusted() != 0 }
}

/// 접근성 요소(소유 · Clone = CFRetain).
pub struct El(CFTypeRef);
unsafe impl Send for El {}
impl Drop for El {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) }
        }
    }
}
impl Clone for El {
    fn clone(&self) -> El {
        El(unsafe { CFRetain(self.0) })
    }
}

impl El {
    pub fn app(pid: i32) -> El {
        let e = El(unsafe { AXUIElementCreateApplication(pid) });
        unsafe { AXUIElementSetMessagingTimeout(e.0, TIMEOUT_S) };
        e
    }
    fn raw(&self, attr: &str) -> Option<Cf> {
        let a = cfstr(attr);
        let mut out: CFTypeRef = std::ptr::null();
        let r = unsafe { AXUIElementCopyAttributeValue(self.0, a.0, &mut out) };
        (r == 0 && !out.is_null()).then_some(Cf(out))
    }
    /// 「값 없음」 과 「못 읽음」 을 가른 글 읽기(VERIFY-IMPL-1 M4) — Ok(None) = 값 없음(kAXErrorNoValue -25212 · AttributeUnsupported -25205 · 성공인데 null) ·
    /// Ok(Some) = 글 · Err(코드) = 그 밖 오류(시한 -25204 등)·글이 아닌 값(-1). 「없음」 이 통과 조건인 칸(AXDocument·AXSubrole)은 이것만 쓴다.
    pub fn str_opt(&self, attr: &str) -> Result<Option<String>, i32> {
        let a = cfstr(attr);
        let mut out: CFTypeRef = std::ptr::null();
        let r = unsafe { AXUIElementCopyAttributeValue(self.0, a.0, &mut out) };
        match r {
            0 if out.is_null() => Ok(None),
            0 => {
                let v = Cf(out);
                to_string(v.0).map(Some).ok_or(-1)
            }
            -25212 | -25205 => Ok(None),
            e => Err(e),
        }
    }
    pub fn str(&self, attr: &str) -> Option<String> {
        self.raw(attr).and_then(|v| to_string(v.0))
    }
    pub fn bool(&self, attr: &str) -> Option<bool> {
        let v = self.raw(attr)?;
        unsafe { (CFGetTypeID(v.0) == CFBooleanGetTypeID()).then(|| CFBooleanGetValue(v.0) != 0) }
    }
    pub fn num(&self, attr: &str) -> Option<i64> {
        let v = self.raw(attr)?;
        unsafe {
            if CFGetTypeID(v.0) != CFNumberGetTypeID() {
                return None;
            }
            let mut n: i64 = 0;
            (CFNumberGetValue(v.0, CF_NUMBER_SINT64, &mut n as *mut i64 as *mut c_void) != 0).then_some(n)
        }
    }
    pub fn range(&self, attr: &str) -> Option<CFRange> {
        let v = self.raw(attr)?;
        let mut r = CFRange::default();
        (unsafe { AXValueGetValue(v.0, AX_VALUE_CFRANGE, &mut r as *mut CFRange as *mut c_void) } != 0).then_some(r)
    }
    pub fn list(&self, attr: &str) -> Vec<El> {
        let Some(v) = self.raw(attr) else { return Vec::new() };
        unsafe {
            if CFGetTypeID(v.0) != CFArrayGetTypeID() {
                return Vec::new();
            }
            (0..CFArrayGetCount(v.0)).map(|i| El::timed(CFRetain(CFArrayGetValueAtIndex(v.0, i)))).collect()
        }
    }
    pub fn el(&self, attr: &str) -> Option<El> {
        let v = self.raw(attr)?;
        Some(El::timed(unsafe { CFRetain(v.0) }))
    }
    /// 꺼낸 요소에도 시한(0.5초)을 건다 — 앱 요소에만 걸면 창·본문 요소 호출의 시한이 보장되지 않음(m5).
    fn timed(r: CFTypeRef) -> El {
        let e = El(r);
        if !e.0.is_null() {
            unsafe { AXUIElementSetMessagingTimeout(e.0, TIMEOUT_S) };
        }
        e
    }
    pub fn settable(&self, attr: &str) -> bool {
        let a = cfstr(attr);
        let mut b: u8 = 0;
        unsafe { AXUIElementIsAttributeSettable(self.0, a.0, &mut b) == 0 && b != 0 }
    }
    pub fn set_str(&self, attr: &str, val: &str) -> Result<(), i32> {
        let a = cfstr(attr);
        let v = cfstr(val);
        match unsafe { AXUIElementSetAttributeValue(self.0, a.0, v.0) } {
            0 => Ok(()),
            e => Err(e),
        }
    }
    /// 시험 준비용(선택 영역 만들기) — 제품 실행 길에서는 쓰지 않는다.
    pub fn set_range(&self, attr: &str, r: CFRange) -> i32 {
        let a = cfstr(attr);
        let v = Cf(unsafe { AXValueCreate(AX_VALUE_CFRANGE, &r as *const CFRange as *const c_void) });
        unsafe { AXUIElementSetAttributeValue(self.0, a.0, v.0) }
    }
    pub fn press(&self) -> i32 {
        let a = cfstr("AXPress");
        unsafe { AXUIElementPerformAction(self.0, a.0) }
    }
    pub fn window_number(&self) -> Option<u32> {
        let mut id: u32 = 0;
        (unsafe { _AXUIElementGetWindow(self.0, &mut id) } == 0 && id != 0).then_some(id)
    }
    pub fn role(&self) -> String {
        self.str("AXRole").unwrap_or_default()
    }
    /// 깊이 우선 — 조건에 맞는 요소(상한 `cap` 개 · 깊이 `depth`).
    pub fn find_all(&self, depth: usize, cap: usize, pred: &dyn Fn(&El) -> bool) -> Vec<El> {
        let mut out = Vec::new();
        fn walk(e: &El, d: usize, cap: usize, pred: &dyn Fn(&El) -> bool, out: &mut Vec<El>) {
            if out.len() >= cap {
                return;
            }
            if pred(e) {
                out.push(e.clone());
            }
            if d == 0 {
                return;
            }
            for c in e.list("AXChildren") {
                walk(&c, d - 1, cap, pred, out);
            }
        }
        walk(self, depth, cap, pred, &mut out);
        out
    }
}
