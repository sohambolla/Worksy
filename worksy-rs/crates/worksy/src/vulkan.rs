//! The Vulkan check behind `worksy doctor`. It lives in the app, not core: core has no GPU code.

/// Names of the Vulkan devices the loader finds.
pub fn devices() -> std::result::Result<Vec<String>, String> {
    use ash::vk;
    // SAFETY: loads the system Vulkan loader; the instance is destroyed before returning.
    unsafe {
        let entry = ash::Entry::load()
            .map_err(|e| format!("no Vulkan loader (install vulkan-icd-loader): {e}"))?;
        let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_1);
        let instance = entry
            .create_instance(
                &vk::InstanceCreateInfo::default().application_info(&app),
                None,
            )
            .map_err(|e| format!("cannot create a Vulkan instance (no driver installed?): {e}"))?;
        let devices = instance.enumerate_physical_devices().map(|ds| {
            ds.into_iter()
                .map(|d| {
                    let props = instance.get_physical_device_properties(d);
                    props
                        .device_name_as_c_str()
                        .map_or_else(|_| "?".into(), |n| n.to_string_lossy().into_owned())
                })
                .collect::<Vec<_>>()
        });
        instance.destroy_instance(None);
        match devices {
            Ok(d) if !d.is_empty() => Ok(d),
            Ok(_) => Err("no Vulkan device found".into()),
            Err(e) => Err(format!("cannot list Vulkan devices: {e}")),
        }
    }
}
