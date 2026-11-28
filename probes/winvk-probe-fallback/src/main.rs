//! Probe: can the GPU use the memory the Windows VM hands out?
//!
//! Imports one VM run into Vulkan with VK_EXT_external_memory_host (a pointer import, as the
//! NVIDIA path in reims-vgpu does), then checks, with transfer commands only:
//!   - the run's address meets the driver's minimum imported-pointer alignment
//!   - a GPU copy from a staging buffer shows up in the host view
//!   - a GPU fill shows up in the host view
//!   - a host write shows up in a GPU copy out to a staging buffer
//! Run on Windows with `cargo run --release` and send back the full output.
mod shim;
mod vm;

use std::ffi::{CStr, c_void};

use ash::{ext, khr, vk};
use shim::HostVm;
use vm::WindowsVm;

fn report<T>(name: &str, r: Result<T, vk::Result>) -> Option<T> {
    match r {
        Ok(v) => {
            println!("PASS {name}");
            Some(v)
        }
        Err(e) => {
            println!("FAIL {name}: {e:?}");
            None
        }
    }
}

/// The lowest memory type index allowed by `bits` that has all of `want`.
fn memory_type(props: &vk::PhysicalDeviceMemoryProperties, bits: u32, want: vk::MemoryPropertyFlags) -> Option<u32> {
    (0..props.memory_type_count).find(|&i| {
        bits & (1 << i) != 0
            && props.memory_types[i as usize].property_flags.contains(want)
    })
}

/// Records one set of commands into a fresh buffer, runs it, and waits for it.
fn submit(
    device: &ash::Device,
    queue: vk::Queue,
    pool: vk::CommandPool,
    record: impl FnOnce(vk::CommandBuffer),
) -> Result<(), vk::Result> {
    let alloc = vk::CommandBufferAllocateInfo::default()
        .command_pool(pool)
        .level(vk::CommandBufferLevel::PRIMARY)
        .command_buffer_count(1);
    let cb = unsafe { device.allocate_command_buffers(&alloc)? }[0];
    unsafe {
        device.begin_command_buffer(cb, &vk::CommandBufferBeginInfo::default())?;
        record(cb);
        device.end_command_buffer(cb)?;
        let fence = device.create_fence(&vk::FenceCreateInfo::default(), None)?;
        let cbs = [cb];
        let submit = vk::SubmitInfo::default().command_buffers(&cbs);
        device.queue_submit(queue, &[submit], fence)?;
        device.wait_for_fences(&[fence], true, u64::MAX)?;
        device.destroy_fence(fence, None);
        device.free_command_buffers(pool, &[cb]);
    }
    Ok(())
}

fn main() {
    let vm = WindowsVm::new();
    let size: u64 = 1 << 20;

    // --- Vulkan up ---
    let entry = match unsafe { ash::Entry::load() } {
        Ok(e) => e,
        Err(e) => {
            println!("FAIL load the Vulkan loader: {e}");
            return;
        }
    };
    let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_2);
    let ici = vk::InstanceCreateInfo::default().application_info(&app);
    let Some(instance) = report("create a Vulkan instance", unsafe { entry.create_instance(&ici, None) }) else {
        return;
    };

    // A physical device with the host-pointer import extension and a transfer queue.
    let Some(pdevs) = report("enumerate physical devices", unsafe { instance.enumerate_physical_devices() }) else {
        return;
    };
    let mut chosen = None;
    for pd in pdevs {
        let Ok(exts) = (unsafe { instance.enumerate_device_extension_properties(pd) }) else {
            continue;
        };
        let has = exts.iter().any(|e| {
            // SAFETY: the driver's extension names are NUL-terminated.
            unsafe { CStr::from_ptr(e.extension_name.as_ptr()) == ext::external_memory_host::NAME }
        });
        let families = unsafe { instance.get_physical_device_queue_family_properties(pd) };
        let transfer = families
            .iter()
            .position(|f| f.queue_flags.contains(vk::QueueFlags::TRANSFER));
        if has {
            if let Some(qf) = transfer {
                chosen = Some((pd, qf as u32));
                break;
            }
        }
    }
    let Some((pd, qf)) = chosen else {
        println!("FAIL a device with VK_EXT_external_memory_host and a transfer queue");
        return;
    };
    let name = unsafe {
        let p = instance.get_physical_device_properties(pd);
        CStr::from_ptr(p.device_name.as_ptr()).to_string_lossy().into_owned()
    };
    println!("PASS device with VK_EXT_external_memory_host: {name}");

    // The driver's minimum alignment for an imported host pointer.
    let mut host_props = vk::PhysicalDeviceExternalMemoryHostPropertiesEXT::default();
    {
        let mut props2 = vk::PhysicalDeviceProperties2::default().push_next(&mut host_props);
        unsafe { instance.get_physical_device_properties2(pd, &mut props2) };
    }
    let min_align = host_props.min_imported_host_pointer_alignment;
    println!("  minimum imported host pointer alignment: {min_align} bytes");

    // --- A logical device ---
    let prio = [1.0f32];
    let qci = [vk::DeviceQueueCreateInfo::default()
        .queue_family_index(qf)
        .queue_priorities(&prio)];
    let dev_exts = [
        khr::external_memory::NAME.as_ptr(),
        ext::external_memory_host::NAME.as_ptr(),
    ];
    let dci = vk::DeviceCreateInfo::default()
        .queue_create_infos(&qci)
        .enabled_extension_names(&dev_exts);
    let Some(device) = report("create a logical device", unsafe { instance.create_device(pd, &dci, None) }) else {
        return;
    };
    let queue = unsafe { device.get_device_queue(qf, 0) };
    let mem_props = unsafe { instance.get_physical_device_memory_properties(pd) };

    // --- The VM run to import ---
    let run = match vm.allocate_anywhere(size) {
        Ok(a) => a,
        Err(e) => {
            println!("FAIL allocate a VM run: {e:?}");
            return;
        }
    };
    let ptr = run.addr();
    println!("  VM run at {ptr:#x} ({} MiB)", size >> 20);
    if ptr as u64 % min_align == 0 {
        println!("PASS the run's address meets the minimum imported alignment");
    } else {
        println!(
            "FAIL the run's address {ptr:#x} is not a multiple of the minimum alignment {min_align}"
        );
    }
    let view = ptr as *mut u8;

    // --- Import it ---
    let host_bits = {
        let fns = ext::external_memory_host::Device::new(&instance, &device);
        let mut props = vk::MemoryHostPointerPropertiesEXT::default();
        let r = unsafe {
            (fns.fp().get_memory_host_pointer_properties_ext)(
                device.handle(),
                vk::ExternalMemoryHandleTypeFlags::HOST_ALLOCATION_EXT,
                ptr as *const c_void,
                &mut props,
            )
        };
        report("query the host pointer's memory types", r.result().map(|_| props.memory_type_bits))
    };
    let Some(host_bits) = host_bits else { return };

    let mut ext_buf = vk::ExternalMemoryBufferCreateInfo::default()
        .handle_types(vk::ExternalMemoryHandleTypeFlags::HOST_ALLOCATION_EXT);
    let bci = vk::BufferCreateInfo::default()
        .size(size)
        .usage(vk::BufferUsageFlags::TRANSFER_SRC | vk::BufferUsageFlags::TRANSFER_DST)
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .push_next(&mut ext_buf);
    let Some(imported) = report("create a buffer for the import", unsafe { device.create_buffer(&bci, None) }) else {
        return;
    };
    let req = unsafe { device.get_buffer_memory_requirements(imported) };
    let (imported, req, idx) = match memory_type(&mem_props, req.memory_type_bits & host_bits, vk::MemoryPropertyFlags::empty()) {
        Some(idx) => {
            println!("PASS a memory type both the buffer and the host pointer accept (spec path)");
            (imported, req, idx)
        }
        None => {
            // The runtime's fallback (host_buffer in the metal2vulkan patch): a buffer
            // without the host-allocation handle type takes the pointer's types.
            println!("  FALLBACK: the spec buffer takes none of the pointer's memory types; making a buffer without the handle type");
            let bci2 = vk::BufferCreateInfo::default()
                .size(size)
                .usage(vk::BufferUsageFlags::TRANSFER_SRC | vk::BufferUsageFlags::TRANSFER_DST)
                .sharing_mode(vk::SharingMode::EXCLUSIVE);
            let Some(plain) = report("create a buffer without the handle type", unsafe { device.create_buffer(&bci2, None) }) else {
                return;
            };
            let preq = unsafe { device.get_buffer_memory_requirements(plain) };
            let Some(pidx) = memory_type(&mem_props, preq.memory_type_bits & host_bits, vk::MemoryPropertyFlags::empty()) else {
                println!("FAIL the fallback buffer shares no memory type with the pointer");
                return;
            };
            println!("PASS the fallback buffer shares a memory type with the pointer");
            (plain, preq, pidx)
        }
    };
    let mut import = vk::ImportMemoryHostPointerInfoEXT::default()
        .handle_type(vk::ExternalMemoryHandleTypeFlags::HOST_ALLOCATION_EXT)
        .host_pointer(view as *mut c_void);
    let mai = vk::MemoryAllocateInfo::default()
        .allocation_size(req.size)
        .memory_type_index(idx)
        .push_next(&mut import);
    let Some(imported_mem) = report("import the VM run as device memory", unsafe { device.allocate_memory(&mai, None) }) else {
        return;
    };
    if report("bind the buffer to the imported memory", unsafe { device.bind_buffer_memory(imported, imported_mem, 0) }).is_none() {
        return;
    }

    // --- A host-visible staging buffer ---
    let sci = vk::BufferCreateInfo::default()
        .size(size)
        .usage(vk::BufferUsageFlags::TRANSFER_SRC | vk::BufferUsageFlags::TRANSFER_DST)
        .sharing_mode(vk::SharingMode::EXCLUSIVE);
    let Some(staging) = report("create a staging buffer", unsafe { device.create_buffer(&sci, None) }) else {
        return;
    };
    let sreq = unsafe { device.get_buffer_memory_requirements(staging) };
    let Some(sidx) = memory_type(
        &mem_props,
        sreq.memory_type_bits,
        vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
    ) else {
        println!("FAIL a host-visible, coherent memory type for staging");
        return;
    };
    let sma = vk::MemoryAllocateInfo::default()
        .allocation_size(sreq.size)
        .memory_type_index(sidx);
    let Some(staging_mem) = report("allocate staging memory", unsafe { device.allocate_memory(&sma, None) }) else {
        return;
    };
    let _ = unsafe { device.bind_buffer_memory(staging, staging_mem, 0) };
    let Some(staging_ptr) = report("map staging memory", unsafe {
        device.map_memory(staging_mem, 0, size, vk::MemoryMapFlags::empty())
    }) else {
        return;
    };
    let staging_bytes = staging_ptr as *mut u8;

    // --- Command pool ---
    let pci = vk::CommandPoolCreateInfo::default().queue_family_index(qf);
    let Some(pool) = report("create a command pool", unsafe { device.create_command_pool(&pci, None) }) else {
        return;
    };

    // Test 1: GPU copy from staging into the imported memory, seen by the host view.
    unsafe { std::ptr::write_bytes(staging_bytes, 0xa5, size as usize) };
    let copy = vk::BufferCopy::default().size(size);
    let r = submit(&device, queue, pool, |cb| unsafe {
        device.cmd_copy_buffer(cb, staging, imported, &[copy]);
    });
    if report("GPU copy staging -> imported memory", r).is_some() {
        let seen = unsafe { std::slice::from_raw_parts(view, size as usize) };
        let ok = seen.iter().all(|&b| b == 0xa5);
        println!(
            "{} host view sees the GPU copy",
            if ok { "PASS" } else { "FAIL" }
        );
    }

    // Test 2: GPU fill of the imported memory, seen by the host view.
    let r = submit(&device, queue, pool, |cb| unsafe {
        device.cmd_fill_buffer(cb, imported, 0, size, 0x7777_7777);
    });
    if report("GPU fill of imported memory", r).is_some() {
        let seen = unsafe { std::slice::from_raw_parts(view, size as usize) };
        let ok = seen.iter().all(|&b| b == 0x77);
        println!(
            "{} host view sees the GPU fill",
            if ok { "PASS" } else { "FAIL" }
        );
    }

    // Test 3: host write to the view, seen by a GPU copy out to staging.
    unsafe { std::ptr::write_bytes(view, 0x3c, size as usize) };
    unsafe { std::ptr::write_bytes(staging_bytes, 0, size as usize) };
    let r = submit(&device, queue, pool, |cb| unsafe {
        device.cmd_copy_buffer(cb, imported, staging, &[copy]);
    });
    if report("GPU copy imported -> staging", r).is_some() {
        let seen = unsafe { std::slice::from_raw_parts(staging_bytes, size as usize) };
        let ok = seen.iter().all(|&b| b == 0x3c);
        println!(
            "{} the GPU sees the host write",
            if ok { "PASS" } else { "FAIL" }
        );
    }

    println!("probe finished; send back the full output");
}
