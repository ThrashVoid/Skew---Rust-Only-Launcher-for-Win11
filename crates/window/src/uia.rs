//! What screen readers and other tools see of a window: its buttons, fields and lists, with the rows that are painted.
//!
//! Nothing here costs anything until somebody asks. From then on every repaint leaves a copy of what is shown, and the
//! answers come from that copy.
// The names of the constants come from Windows.
#![allow(non_upper_case_globals)]
use crate::host::{push, Ev};
use skew_core::Rect;
use skew_platform::util::{hwnd, id as handle};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

/// What somebody wants from a place.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Press,
    Text(String),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Role {
    Button,
    Field,
    List,
    Row,
}
#[derive(Clone, Debug)]
pub struct Node {
    pub id: usize,
    /// The list it is in; 0 outside of lists.
    pub parent: usize,
    pub name: String,
    pub role: Role,
    /// In pixels of the inside of the window.
    pub r: Rect,
    pub text: Option<String>,
    pub hidden: bool,
}
#[derive(Default)]
pub struct Snap {
    pub title: String,
    pub nodes: Vec<Node>,
    pub focus: usize,
}
impl Snap {
    fn node(&self, id: usize) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }
    fn kids(&self, id: usize) -> impl DoubleEndedIterator<Item = &Node> {
        self.nodes.iter().filter(move |n| n.parent == id)
    }
}
thread_local! {
    static SNAP: RefCell<Rc<Snap>> = RefCell::default();
    static WANTED: Cell<bool> = const { Cell::new(false) };
}
fn snap() -> Rc<Snap> {
    SNAP.with_borrow(|s| s.clone())
}
/// Somebody has asked since the window is there.
pub fn wanted() -> bool {
    WANTED.get()
}

// Numbers for places. Those in lists stay the same while the list scrolls.
const LIST: u32 = 25;
const ROW: u32 = 4;
/// The `n`th place outside of lists.
pub fn plain(n: usize) -> usize {
    n + 1
}
/// List number `list`; its rows are in between this and the next.
pub fn list(list: usize) -> usize {
    (list + 1) << LIST
}
/// The `nth` place in a row of a list. The first is the row itself.
pub fn row(list_no: usize, row: usize, nth: usize) -> usize {
    list(list_no) | ((row + 1) << ROW & ((1 << LIST) - 1)) | nth.min((1 << ROW) - 1)
}

/// Copy what is shown now, and say where the keyboard is when it has moved.
pub fn publish(win: isize, s: Snap) {
    let (was, now) = (snap().focus, s.focus);
    SNAP.set(Rc::new(s));
    if now != was && now != 0 && listening() {
        let it: IRawElementProviderSimple = Item { win, id: now }.into();
        unsafe {
            let _ = UiaRaiseAutomationEvent(&it, UIA_AutomationFocusChangedEventId);
        }
    }
}
fn listening() -> bool {
    unsafe { UiaClientsAreListening().as_bool() }
}
/// Say something that has no place of its own, such as the row the arrows have reached.
pub fn announce(win: isize, text: &str) {
    if text.is_empty() || !wanted() || !listening() {
        return;
    }
    let root: IRawElementProviderSimple = Root { win }.into();
    unsafe {
        let _ = UiaRaiseNotificationEvent(&root, NotificationKind_Other, NotificationProcessing_ImportantMostRecent, &BSTR::from(text), &BSTR::from("skew"));
    }
}
pub fn forget(win: isize) {
    if WANTED.replace(false) {
        SNAP.take();
        unsafe {
            UiaReturnRawElementProvider(hwnd(win), WPARAM(0), LPARAM(0), None);
        }
    }
}
pub fn answer(h: HWND, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if l.0 as i32 != UiaRootObjectId {
        return None;
    }
    if !WANTED.replace(true) {
        // The first copy.
        push(Ev::Told);
    }
    let root: IRawElementProviderSimple = Root { win: handle(h) }.into();
    Some(unsafe { UiaReturnRawElementProvider(h, w, l, &root) })
}

fn missing() -> Error {
    Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
}
/// "There is none" is not an error, but this is how it is said.
fn nothing<T>() -> Result<T> {
    Err(Error::empty())
}
fn origin(win: isize) -> (f32, f32) {
    let mut p = POINT::default();
    let _ = unsafe { ClientToScreen(hwnd(win), &mut p) };
    (p.x as f32, p.y as f32)
}

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot)]
struct Root {
    win: isize,
}
impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }
    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        nothing()
    }
    fn GetPropertyValue(&self, p: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(match p {
            UIA_NamePropertyId => VARIANT::from(snap().title.as_str()),
            UIA_ControlTypePropertyId => VARIANT::from(UIA_WindowControlTypeId.0),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(true),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(hwnd(self.win)) }
    }
}
impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let s = snap();
        let to = match d {
            NavigateDirection_FirstChild => s.kids(0).next(),
            NavigateDirection_LastChild => s.kids(0).next_back(),
            _ => None,
        };
        to.map(|n| Item { win: self.win, id: n.id }.into()).ok_or(Error::empty())
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let mut w = RECT::default();
        unsafe { GetWindowRect(hwnd(self.win), &mut w)? };
        Ok(UiaRect { left: w.left as f64, top: w.top as f64, width: (w.right - w.left) as f64, height: (w.bottom - w.top) as f64 })
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root { win: self.win }.into())
    }
}
impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let (ox, oy) = origin(self.win);
        let (x, y) = (x as f32 - ox, y as f32 - oy);
        // Later places lie above earlier ones, and those in a list come after it.
        let s = snap();
        let hit = s.nodes.iter().rfind(|n| !n.hidden && n.r.contains(x, y));
        hit.map(|n| Item { win: self.win, id: n.id }.into()).ok_or(Error::empty())
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        let s = snap();
        s.node(s.focus).map(|n| Item { win: self.win, id: n.id }.into()).ok_or(Error::empty())
    }
}

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IInvokeProvider, IValueProvider)]
struct Item {
    win: isize,
    id: usize,
}
impl Item {
    fn get<T>(&self, f: impl FnOnce(&Node) -> T) -> Result<T> {
        snap().node(self.id).map(f).ok_or_else(missing)
    }
    fn again(&self) -> Item {
        Item { win: self.win, id: self.id }
    }
}
impl IRawElementProviderSimple_Impl for Item_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }
    fn GetPatternProvider(&self, p: UIA_PATTERN_ID) -> Result<IUnknown> {
        match (p, self.get(|n| n.role)?) {
            (UIA_InvokePatternId, Role::Button | Role::Row) => IInvokeProvider::from(self.again()).cast(),
            (UIA_ValuePatternId, Role::Field) => IValueProvider::from(self.again()).cast(),
            _ => nothing(),
        }
    }
    fn GetPropertyValue(&self, p: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let focus = snap().focus == self.id;
        self.get(|n| match p {
            UIA_NamePropertyId => VARIANT::from(n.name.as_str()),
            UIA_ControlTypePropertyId => VARIANT::from(
                match n.role {
                    Role::Button => UIA_ButtonControlTypeId,
                    Role::Field => UIA_EditControlTypeId,
                    Role::List => UIA_ListControlTypeId,
                    Role::Row => UIA_ListItemControlTypeId,
                }
                .0,
            ),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(matches!(n.role, Role::Button | Role::Field)),
            UIA_HasKeyboardFocusPropertyId => VARIANT::from(focus),
            UIA_IsEnabledPropertyId | UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => VARIANT::from(true),
            UIA_IsOffscreenPropertyId => VARIANT::from(n.hidden),
            UIA_AutomationIdPropertyId => VARIANT::from(format!("{:x}", n.id).as_str()),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        nothing()
    }
}
impl IRawElementProviderFragment_Impl for Item_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let s = snap();
        let me = s.node(self.id).ok_or_else(missing)?;
        let near = |by: isize| {
            let all: Vec<&Node> = s.kids(me.parent).collect();
            let i = all.iter().position(|n| n.id == me.id)?;
            all.get(i.checked_add_signed(by)?).copied()
        };
        let to = match d {
            NavigateDirection_Parent if me.parent == 0 => return Ok(Root { win: self.win }.into()),
            NavigateDirection_Parent => s.node(me.parent),
            NavigateDirection_NextSibling => near(1),
            NavigateDirection_PreviousSibling => near(-1),
            NavigateDirection_FirstChild => s.kids(me.id).next(),
            NavigateDirection_LastChild => s.kids(me.id).next_back(),
            _ => None,
        };
        to.map(|n| Item { win: self.win, id: n.id }.into()).ok_or(Error::empty())
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        unsafe {
            let a = SafeArrayCreateVector(VT_I4, 0, 2);
            for (i, v) in [UiaAppendRuntimeId as i32, self.id as i32].iter().enumerate() {
                SafeArrayPutElement(a, &(i as i32), v as *const i32 as _)?;
            }
            Ok(a)
        }
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let (x, y) = origin(self.win);
        self.get(|n| UiaRect { left: (x + n.r.x) as f64, top: (y + n.r.y) as f64, width: n.r.w as f64, height: n.r.h as f64 })
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root { win: self.win }.into())
    }
}
impl IInvokeProvider_Impl for Item_Impl {
    fn Invoke(&self) -> Result<()> {
        self.get(|_| ())?;
        push(Ev::Ask(self.id, Ask::Press));
        Ok(())
    }
}
impl IValueProvider_Impl for Item_Impl {
    fn SetValue(&self, v: &PCWSTR) -> Result<()> {
        push(Ev::Ask(self.id, Ask::Text(unsafe { v.to_string()? })));
        Ok(())
    }
    fn Value(&self) -> Result<BSTR> {
        self.get(|n| BSTR::from(n.text.as_deref().unwrap_or_default()))
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(false.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_two_places_have_the_same_number() {
        let mut all = vec![0, plain(0), plain(500), list(0), list(1)];
        for l in 0..2 {
            for r in [0, 1, 99_999] {
                all.extend([row(l, r, 0), row(l, r, 1), row(l, r, 14)]);
            }
        }
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n);
    }
}
