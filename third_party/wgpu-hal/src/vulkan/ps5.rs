//! PlayStation 5: RADV linked into the title, presenting on the display itself.
//!
//! There is no Vulkan loader and no window system. The driver's own entry point replaces the
//! library, and `VK_KHR_display` replaces the window.

use alloc::string::ToString;
use core::ffi::c_char;
use core::sync::atomic::{AtomicU32, Ordering};

use ash::{khr, vk};

unsafe extern "C" {
    /// winit's, which tells the game the display's rate.
    static PS5_DISPLAY_MILLIHERTZ: AtomicU32;
}

unsafe extern "system" {
    /// Exported by a Vulkan driver for its loader; here the title calls it directly.
    fn vk_icdGetInstanceProcAddr(
        instance: vk::Instance,
        name: *const c_char,
    ) -> vk::PFN_vkVoidFunction;
}

pub(super) fn entry() -> ash::Entry {
    // SAFETY: the linked driver's `vkGetInstanceProcAddr`, which lives as long as the title.
    unsafe {
        ash::Entry::from_static_fn(ash::StaticFn {
            get_instance_proc_addr: vk_icdGetInstanceProcAddr,
        })
    }
}

impl super::Instance {
    /// A surface on `plane` of the console's display, in its largest mode at the highest rate.
    pub(super) fn create_surface_on_ps5_display(
        &self,
        plane: u32,
    ) -> Result<super::Surface, crate::InstanceError> {
        if !self.shared.extensions.contains(&khr::display::NAME) {
            return Err(crate::InstanceError::new(
                "Vulkan driver does not support VK_KHR_display".to_string(),
            ));
        }
        let failed = |what: &str| {
            let what = what.to_string();
            move |e: vk::Result| crate::InstanceError::with_source(what, e)
        };
        let missing = |what: &str| crate::InstanceError::new(what.to_string());
        let display_instance = khr::display::Instance::new(&self.shared.entry, &self.shared.raw);

        // SAFETY: every handle comes from this instance, and the create info outlives its call.
        let surface = unsafe {
            let physical_device = self
                .shared
                .raw
                .enumerate_physical_devices()
                .map_err(failed("vkEnumeratePhysicalDevices failed"))?
                .into_iter()
                .next()
                .ok_or_else(|| missing("the Vulkan driver lists no device"))?;
            let display = display_instance
                .get_physical_device_display_properties(physical_device)
                .map_err(failed("vkGetPhysicalDeviceDisplayPropertiesKHR failed"))?
                .first()
                .ok_or_else(|| missing("the Vulkan driver lists no display"))?
                .display;
            let mode = display_instance
                .get_display_mode_properties(physical_device, display)
                .map_err(failed("vkGetDisplayModePropertiesKHR failed"))?
                .into_iter()
                .max_by_key(|mode| {
                    let size = mode.parameters.visible_region;
                    (
                        u64::from(size.width) * u64::from(size.height),
                        mode.parameters.refresh_rate,
                    )
                })
                .ok_or_else(|| missing("the display lists no mode"))?;
            PS5_DISPLAY_MILLIHERTZ.store(mode.parameters.refresh_rate, Ordering::Relaxed);
            let info = vk::DisplaySurfaceCreateInfoKHR::default()
                .display_mode(mode.display_mode)
                .plane_index(plane)
                .plane_stack_index(0)
                .transform(vk::SurfaceTransformFlagsKHR::IDENTITY)
                .global_alpha(1.0)
                .alpha_mode(vk::DisplayPlaneAlphaFlagsKHR::OPAQUE)
                .image_extent(mode.parameters.visible_region);
            display_instance
                .create_display_plane_surface(&info, None)
                .map_err(failed("vkCreateDisplayPlaneSurfaceKHR failed"))?
        };
        Ok(self.create_surface_from_vk_surface_khr(surface, None))
    }
}
