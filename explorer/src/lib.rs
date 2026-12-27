//! Native IExplorerCommand server. Never run a codec inside Explorer.
#![cfg(windows)]

mod commands;
#[cfg(test)]
mod tests;

use commands::Menu;
use std::{
    ffi::c_void,
    ptr::null_mut,
    sync::atomic::{AtomicU32, Ordering::SeqCst},
};
use windows::{
    Win32::{
        Foundation::{CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_POINTER, S_FALSE, S_OK},
        System::Com::{IClassFactory, IClassFactory_Impl},
        UI::Shell::IExplorerCommand,
    },
    core::{BOOL, GUID, HRESULT, IUnknown, Interface, Ref, Result, implement},
};

const CLASS: GUID = GUID::from_u128(0x1881eceb_46a5_4cdf_8da5_e7a3280823a2);
static OBJECTS: AtomicU32 = AtomicU32::new(0);
static LOCKS: AtomicU32 = AtomicU32::new(0);

// The factory, commands and enumerators can outlive one another.
struct ModuleRef;

impl ModuleRef {
    fn acquire() -> Self {
        OBJECTS.fetch_add(1, SeqCst);
        Self
    }
}

impl Drop for ModuleRef {
    fn drop(&mut self) {
        OBJECTS.fetch_sub(1, SeqCst);
    }
}

#[implement(IClassFactory)]
struct Factory {
    _module: ModuleRef,
}

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        iid: *const GUID,
        out: *mut *mut c_void,
    ) -> Result<()> {
        if iid.is_null() || out.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: COM supplies a writable interface pointer and a valid IID.
        unsafe { out.write(null_mut()) };
        if !outer.is_null() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let menu: IExplorerCommand = Menu::root().into();
        // SAFETY: QueryInterface adds the reference returned to the caller.
        unsafe { menu.query(iid, out).ok() }
    }

    fn LockServer(&self, lock: BOOL) -> Result<()> {
        if lock.as_bool() {
            LOCKS.fetch_add(1, SeqCst);
        } else {
            LOCKS
                .fetch_update(SeqCst, SeqCst, |n| n.checked_sub(1))
                .ok();
        }
        Ok(())
    }
}

#[unsafe(no_mangle)]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    if OBJECTS.load(SeqCst) == 0 && LOCKS.load(SeqCst) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}

#[unsafe(no_mangle)]
unsafe extern "system" fn DllGetClassObject(
    clsid: *const GUID,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if clsid.is_null() || iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    // SAFETY: the COM loader provides valid class and interface IDs and a
    // writable pointer. Failure must leave the output pointer null.
    unsafe {
        out.write(null_mut());
        if *clsid != CLASS {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        let factory: IClassFactory = Factory {
            _module: ModuleRef::acquire(),
        }
        .into();
        factory.query(iid, out)
    }
}
