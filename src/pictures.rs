//! Own drawings (48x48) for every kind of device, port and radio. Nothing here
//! is taken from a vendor.

use crate::tree::Icon;

/// What the owner may pick for a device.
pub const CHOICES: [Icon; 27] = [
    Icon::Computer, Icon::Laptop, Icon::Phone, Icon::Iphone, Icon::Tablet, Icon::Reader, Icon::Screen, Icon::Server,
    Icon::Camera, Icon::Plug, Icon::Speaker, Icon::Watch, Icon::Console, Icon::Streamer, Icon::Printer, Icon::Router, Icon::Device,
    Icon::Bulb, Icon::Thermostat, Icon::Vacuum, Icon::Hub, Icon::AccessPoint, Icon::Appliance, Icon::Lock, Icon::Sensor, Icon::Board, Icon::DeskPhone,
];

/// "phone" -> the phone picture.
pub fn by_name(name: &str) -> Option<Icon> {
    CHOICES.into_iter().find(|&icon| symbol(icon).0.strip_prefix("tpi-") == Some(name))
}

pub const GRADIENTS: &str = concat!(
    "<linearGradient id=\"tpg-screen\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"><stop offset=\"0\" stop-color=\"#38bdf8\"/><stop offset=\"1\" stop-color=\"#4f46e5\"/></linearGradient>",
    "<linearGradient id=\"tpg-wall\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"><stop offset=\"0\" stop-color=\"#f0abfc\"/><stop offset=\"1\" stop-color=\"#6366f1\"/></linearGradient>",
    "<radialGradient id=\"tpg-globe\" cx=\".35\" cy=\".3\" r=\".85\"><stop offset=\"0\" stop-color=\"#7dd3fc\"/><stop offset=\".55\" stop-color=\"#2563eb\"/><stop offset=\"1\" stop-color=\"#1e3a8a\"/></radialGradient>",
    "<radialGradient id=\"tpg-glow\" cx=\".4\" cy=\".35\" r=\".7\"><stop offset=\"0\" stop-color=\"#fef9c3\"/><stop offset=\".6\" stop-color=\"#fde047\"/><stop offset=\"1\" stop-color=\"#f59e0b\"/></radialGradient>",
    "<radialGradient id=\"tpg-puck\" cx=\".38\" cy=\".3\" r=\".8\"><stop offset=\"0\" stop-color=\"#fff\"/><stop offset=\".6\" stop-color=\"#e2e8f0\"/><stop offset=\"1\" stop-color=\"#94a3b8\"/></radialGradient>",
    "<linearGradient id=\"tpg-pcb\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"><stop offset=\"0\" stop-color=\"#22c55e\"/><stop offset=\"1\" stop-color=\"#15803d\"/></linearGradient>",
    "<linearGradient id=\"tpg-metal\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"0\" stop-color=\"#e5e7eb\"/><stop offset=\"1\" stop-color=\"#8b95a5\"/></linearGradient>",
    "<linearGradient id=\"tpg-dark\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"0\" stop-color=\"#4b5563\"/><stop offset=\"1\" stop-color=\"#1f2937\"/></linearGradient>",
);

/// Symbol id and its content.
pub fn symbol(icon: Icon) -> (&'static str, &'static str) {
    match icon {
        // A network socket seen from the front: metal plate, dark opening with its latch notch, gold contacts.
        Icon::Port => (
            "tpi-port",
            "<rect x=\"5\" y=\"8\" width=\"38\" height=\"32\" rx=\"5\" fill=\"url(#tpg-metal)\" stroke=\"#8b95a5\" stroke-width=\".7\"/><path fill=\"url(#tpg-dark)\" stroke=\"#111827\" stroke-width=\".7\" d=\"M11 14h26v16h-6v5H17v-5h-6z\"/><path stroke=\"#fbbf24\" stroke-width=\"1.300\" stroke-linecap=\"round\" d=\"M15.200 17v7M17.700 17v7M20.200 17v7M22.700 17v7M25.200 17v7M27.700 17v7M30.200 17v7M32.700 17v7\"/><circle cx=\"13\" cy=\"11\" r=\"1.600\" fill=\"#4ade80\"/><circle cx=\"35\" cy=\"11\" r=\"1.600\" fill=\"#f59e0b\"/>",
        ),
        // A radio: the Wi-Fi arcs on a glossy tile.
        Icon::Wifi => (
            "tpi-wifi",
            "<rect x=\"6\" y=\"6\" width=\"36\" height=\"36\" rx=\"10\" fill=\"url(#tpg-screen)\" stroke=\"#93c5fd\" stroke-width=\".8\"/><path fill=\"none\" stroke=\"#fff\" stroke-width=\"3\" stroke-linecap=\"round\" d=\"M12 20a17 17 0 0 1 24 0M16.500 25a10.500 10.500 0 0 1 15 0M21 30a4.500 4.500 0 0 1 6 0\"/><circle cx=\"24\" cy=\"35\" r=\"2.200\" fill=\"#fff\"/>",
        ),
        // A flat box with a row of eight sockets and a light under each.
        Icon::Switch => (
            "tpi-switch",
            "<rect x=\"6\" y=\"35\" width=\"7\" height=\"3\" rx=\"1\" fill=\"#4b5563\"/><rect x=\"35\" y=\"35\" width=\"7\" height=\"3\" rx=\"1\" fill=\"#4b5563\"/><path fill=\"url(#tpg-metal)\" stroke=\"#8b95a5\" stroke-width=\".7\" d=\"M5 10h38l3 5H2z\"/><rect x=\"2\" y=\"15\" width=\"44\" height=\"20\" rx=\"3\" fill=\"url(#tpg-dark)\" stroke=\"#9ca3af\" stroke-width=\".7\"/><path fill=\"#0b0f19\" d=\"M5 19h3.600v5H5zM9.800 19h3.600v5H9.800zM14.600 19h3.600v5h-3.600zM19.400 19h3.600v5h-3.600zM24.200 19h3.600v5h-3.600zM29 19h3.600v5H29zM33.800 19h3.600v5h-3.600zM38.600 19h3.600v5h-3.600z\"/><path stroke=\"#4ade80\" stroke-width=\"2\" stroke-linecap=\"round\" d=\"M6.800 29.500h.01M11.600 29.500h.01M16.400 29.500h.01M21.200 29.500h.01M26 29.500h.01M30.800 29.500h.01M35.600 29.500h.01M40.400 29.500h.01\"/>",
        ),
        // Switched off: a dark disc with a power sign.
        Icon::Offline => (
            "tpi-offline",
            "<circle cx=\"24\" cy=\"24\" r=\"20\" fill=\"url(#tpg-dark)\" stroke=\"#9ca3af\" stroke-width=\".8\"/><path fill=\"none\" stroke=\"#e5e7eb\" stroke-width=\"3\" stroke-linecap=\"round\" d=\"M24 12v11M17.600 17.600a9.050 9.050 0 1 0 12.800 0\"/>",
        ),
        // A shield with a padlock.
        Icon::Vpn => (
            "tpi-vpn",
            "<path fill=\"url(#tpg-screen)\" stroke=\"#93c5fd\" stroke-width=\".8\" stroke-linejoin=\"round\" d=\"M24 4l16 6v13c0 10-7 17-16 21C15 40 8 33 8 23V10z\"/><path fill=\"none\" stroke=\"#fff\" stroke-width=\"2.400\" stroke-linecap=\"round\" d=\"M20 23v-3.500a4 4 0 0 1 8 0V23\"/><rect x=\"17\" y=\"23\" width=\"14\" height=\"11\" rx=\"2.500\" fill=\"#fff\"/><circle cx=\"24\" cy=\"28\" r=\"1.800\" fill=\"#4f46e5\"/>",
        ),
        // A box seen from a corner: containers and virtual machines.
        Icon::Containers => (
            "tpi-containers",
            "<path fill=\"#3730a3\" stroke=\"#9ca3af\" stroke-width=\".7\" stroke-linejoin=\"round\" d=\"M40 14L24 23v19l16-9z\"/><path fill=\"url(#tpg-screen)\" stroke=\"#9ca3af\" stroke-width=\".7\" stroke-linejoin=\"round\" d=\"M8 14l16 9v19L8 33z\"/><path fill=\"url(#tpg-metal)\" stroke=\"#9ca3af\" stroke-width=\".7\" stroke-linejoin=\"round\" d=\"M24 5l16 9-16 9-16-9z\"/><path stroke=\"#fff\" stroke-opacity=\".45\" stroke-width=\"1.200\" stroke-linecap=\"round\" d=\"M11 17.500l10 5.600\"/>",
        ),
        Icon::Internet => (
            "tpi-internet",
            "<circle cx=\"24\" cy=\"24\" r=\"21.500\" fill=\"url(#tpg-globe)\" stroke=\"#93c5fd\" stroke-width=\".8\"/><path fill=\"#86efac\" opacity=\".9\" d=\"M14 12c4-2 8 0 9 3s-3 4-4 7-5 1-7-1-2-7 2-9zM27 20c3-1 7 1 8 4s-1 5-3 7-5-1-6-4 0-6 1-7zM17 31c3 0 6 2 5 5s-4 4-6 2-2-6 1-7z\"/><path fill=\"none\" stroke=\"#fff\" stroke-opacity=\".28\" stroke-width=\".9\" d=\"M24 2.500c-9 6-9 37 0 43M24 2.500c9 6 9 37 0 43M3 24h42\"/><ellipse cx=\"16.500\" cy=\"13\" rx=\"7\" ry=\"3.800\" transform=\"rotate(-32 16.500 13)\" fill=\"#fff\" opacity=\".35\"/>",
        ),
        Icon::Router => (
            "tpi-router",
            "<path fill=\"url(#tpg-dark)\" stroke=\"#9ca3af\" stroke-width=\".7\" d=\"M5 8h3l1 20H6zM15 4h3v22h-3zM30 4h3v22h-3zM40 8h3l-1 20h-3z\"/><path fill=\"url(#tpg-metal)\" d=\"M9 25h30l6 9H3z\"/><rect x=\"3\" y=\"34\" width=\"42\" height=\"9\" rx=\"2\" fill=\"url(#tpg-dark)\" stroke=\"#9ca3af\" stroke-width=\".7\"/><path stroke=\"#4ade80\" stroke-width=\"2\" stroke-linecap=\"round\" d=\"M9 38.500h.01M14 38.500h.01M19 38.500h.01\"/><path fill=\"#0b0f19\" d=\"M26 36h4v4h-4zM32 36h4v4h-4zM38 36h4v4h-4z\"/>",
        ),
        Icon::Computer => (
            "tpi-computer",
            "<g transform=\"translate(0 10.1) scale(.381)\"><rect width=\"86\" height=\"58\" rx=\"4\" fill=\"#111318\" stroke=\"#8b95a5\" stroke-width=\"1.500\"/><path fill=\"#2563eb\" d=\"M4 4h78v50H4z\"/><path fill=\"#38bdf8\" d=\"M4 54V38C28 16 50 44 82 20v34z\"/><path fill=\"#8b95a5\" d=\"M36 58h14l3 16H33z\"/><rect x=\"26\" y=\"74\" width=\"34\" height=\"5\" rx=\"2.500\" fill=\"#cbd2dc\"/><rect x=\"94\" y=\"-6\" width=\"32\" height=\"85\" rx=\"4\" fill=\"#2b2f37\" stroke=\"#8b95a5\" stroke-width=\"1.500\"/><g fill=\"#4b5260\"><rect x=\"99\" y=\"1\" width=\"22\" height=\"4\" rx=\"2\"/><rect x=\"99\" y=\"8\" width=\"22\" height=\"4\" rx=\"2\"/></g><circle cx=\"110\" cy=\"22\" r=\"4\" fill=\"#38bdf8\"/><path stroke=\"#4b5260\" stroke-width=\"2\" d=\"M100 56h20M100 62h20M100 68h20\"/></g>",
        ),
        Icon::Laptop => (
            "tpi-laptop",
            "<g transform=\"translate(0 9.6) scale(.436)\"><rect x=\"12\" y=\"0\" width=\"86\" height=\"56\" rx=\"5\" fill=\"#111318\" stroke=\"#cbd2dc\" stroke-width=\"1.500\"/><path fill=\"#4f46e5\" d=\"M16 4h78v48H16z\"/><path fill=\"#c084fc\" d=\"M16 52V34C40 14 62 42 94 18v34z\"/><rect x=\"47\" y=\"4\" width=\"16\" height=\"4\" rx=\"2\" fill=\"#111318\"/><path fill=\"#cbd2dc\" d=\"M0 59h110l-5 7H5z\"/><rect x=\"44\" y=\"59\" width=\"22\" height=\"3\" rx=\"1.500\" fill=\"#8b95a5\"/></g>",
        ),
        // A phone seen from the front, with a hole for the camera.
        Icon::Phone => (
            "tpi-phone",
            "<g transform=\"translate(13.2 1) scale(.469)\"><rect width=\"46\" height=\"98\" rx=\"5\" fill=\"#b9b4e8\" stroke=\"#d9d6f6\" stroke-width=\"1.500\"/><rect x=\"3\" y=\"3\" width=\"40\" height=\"92\" rx=\"3\" fill=\"#6d63c9\"/><path fill=\"#9a8fe6\" d=\"M3 70C16 40 30 66 43 28v64q0 3-3 3H6q-3 0-3-3z\"/><path fill=\"#c3b5f5\" d=\"M3 84C18 62 28 88 43 58v34q0 3-3 3H6q-3 0-3-3z\"/><circle cx=\"23\" cy=\"10\" r=\"2.500\" fill=\"#16181d\"/></g>",
        ),
        // Seen from the back: three lenses on a raised plate.
        Icon::Iphone => (
            "tpi-iphone",
            "<g transform=\"translate(12.75 1) scale(.469)\"><rect width=\"48\" height=\"98\" rx=\"11\" fill=\"#7a2f3a\" stroke=\"#b56a74\" stroke-width=\"1.500\"/><rect x=\"4\" y=\"5\" width=\"40\" height=\"30\" rx=\"8\" fill=\"#8f3b47\"/><g fill=\"#16181d\" stroke=\"#c98d95\" stroke-width=\"1.500\"><circle cx=\"14\" cy=\"13\" r=\"6\"/><circle cx=\"14\" cy=\"27\" r=\"6\"/><circle cx=\"29\" cy=\"20\" r=\"6\"/></g><g fill=\"#3b5a8a\"><circle cx=\"14\" cy=\"13\" r=\"2\"/><circle cx=\"14\" cy=\"27\" r=\"2\"/><circle cx=\"29\" cy=\"20\" r=\"2\"/></g><circle cx=\"38\" cy=\"11\" r=\"2\" fill=\"#f5d9a8\"/></g>",
        ),
        Icon::Tablet => (
            "tpi-tablet",
            "<rect x=\"7\" y=\"2\" width=\"34\" height=\"44\" rx=\"4.500\" fill=\"url(#tpg-dark)\" stroke=\"#9ca3af\" stroke-width=\".9\"/><rect x=\"10\" y=\"5\" width=\"28\" height=\"38\" rx=\"1.500\" fill=\"url(#tpg-wall)\"/><circle cx=\"24\" cy=\"3.500\" r=\".9\" fill=\"#9ca3af\"/>",
        ),
        Icon::Reader => (
            "tpi-reader",
            "<rect x=\"8\" y=\"2\" width=\"32\" height=\"44\" rx=\"3\" fill=\"url(#tpg-dark)\" stroke=\"#9ca3af\" stroke-width=\".9\"/><path fill=\"#e7e3d8\" d=\"M11 5h26v33H11z\"/><path stroke=\"#6b6b66\" stroke-width=\"1.300\" d=\"M14 11h20M14 15h18M14 19h20M14 23h15M14 27h20M14 31h12\"/>",
        ),
        Icon::Screen => (
            "tpi-screen",
            "<rect x=\"1\" y=\"7\" width=\"46\" height=\"29\" rx=\"2\" fill=\"url(#tpg-dark)\" stroke=\"#9ca3af\" stroke-width=\".7\"/><path fill=\"url(#tpg-screen)\" d=\"M3 9h42v25H3z\"/><path fill=\"#fff\" opacity=\".85\" d=\"M20 16l10 5.500l-10 5.500z\"/><path fill=\"url(#tpg-metal)\" d=\"M16 36h16l3 5H13z\"/>",
        ),
        Icon::Server => (
            "tpi-server",
            "<rect x=\"6\" y=\"5\" width=\"36\" height=\"38\" rx=\"3\" fill=\"url(#tpg-dark)\" stroke=\"#9ca3af\" stroke-width=\".7\"/><path fill=\"url(#tpg-metal)\" d=\"M10 10h6v25h-6zM17.500 10h6v25h-6zM25 10h6v25h-6zM32.500 10h6v25h-6z\"/><path fill=\"#374151\" d=\"M11 30h4v3h-4zM18.500 30h4v3h-4zM26 30h4v3h-4zM33.500 30h4v3h-4z\"/><path stroke=\"#4ade80\" stroke-width=\"2\" stroke-linecap=\"round\" d=\"M11 39h.01M15 39h.01\"/>",
        ),
        Icon::Camera => (
            "tpi-camera",
            "<rect x=\"12\" y=\"39\" width=\"24\" height=\"6\" rx=\"3\" fill=\"url(#tpg-metal)\"/><path fill=\"#8b95a5\" d=\"M20 32h8v8h-8z\"/><circle cx=\"24\" cy=\"20\" r=\"17\" fill=\"url(#tpg-metal)\"/><circle cx=\"24\" cy=\"20\" r=\"11\" fill=\"url(#tpg-dark)\"/><circle cx=\"24\" cy=\"20\" r=\"5.500\" fill=\"url(#tpg-screen)\"/><circle cx=\"21.500\" cy=\"17.500\" r=\"1.600\" fill=\"#fff\"/>",
        ),
        Icon::Plug => (
            "tpi-plug",
            "<rect x=\"7\" y=\"7\" width=\"34\" height=\"34\" rx=\"10\" fill=\"url(#tpg-metal)\"/><circle cx=\"24\" cy=\"24\" r=\"11\" fill=\"#f3f4f6\" stroke=\"#8b95a5\"/><path stroke=\"#374151\" stroke-width=\"4\" stroke-linecap=\"round\" d=\"M19.500 24h.01M28.500 24h.01\"/><circle cx=\"35\" cy=\"13\" r=\"1.800\" fill=\"#38bdf8\"/>",
        ),
        Icon::Speaker => (
            "tpi-speaker",
            "<rect x=\"11\" y=\"4\" width=\"26\" height=\"40\" rx=\"11\" fill=\"url(#tpg-dark)\" stroke=\"#9ca3af\" stroke-width=\".7\"/><ellipse cx=\"24\" cy=\"10\" rx=\"9\" ry=\"3.500\" fill=\"url(#tpg-wall)\"/><path stroke=\"#6b7280\" stroke-width=\"1.600\" stroke-linecap=\"round\" stroke-dasharray=\".01 4\" d=\"M15 19h20M17 23h18M15 27h20M17 31h18M15 35h20\"/>",
        ),
        Icon::Watch => (
            "tpi-watch",
            "<rect x=\"16\" y=\"1\" width=\"16\" height=\"46\" rx=\"4\" fill=\"#6b7280\"/><rect x=\"10\" y=\"11\" width=\"28\" height=\"26\" rx=\"8\" fill=\"url(#tpg-dark)\" stroke=\"#9ca3af\" stroke-width=\".9\"/><rect x=\"13\" y=\"14\" width=\"22\" height=\"20\" rx=\"5\" fill=\"url(#tpg-wall)\"/><path stroke=\"#fff\" stroke-width=\"1.600\" stroke-linecap=\"round\" d=\"M24 19v5l4 3\"/>",
        ),
        Icon::Console => (
            "tpi-console",
            "<path fill=\"url(#tpg-dark)\" stroke=\"#9ca3af\" stroke-width=\".9\" d=\"M13 13h22c8 0 11 16 11 21s-6 6-9 1l-4-5H15l-4 5c-3 5-9 4-9-1s3-21 11-21z\"/><path stroke=\"#e5e7eb\" stroke-width=\"2.400\" d=\"M13 18v8M9 22h8\"/><path stroke=\"#38bdf8\" stroke-width=\"3.500\" stroke-linecap=\"round\" d=\"M33 19h.01M38 24h.01\"/>",
        ),
        // A set-top box: a squat dark slab with a status light.
        Icon::Streamer => (
            "tpi-streamer",
            r##"<ellipse cx="24" cy="40" rx="20" ry="3" fill="#000" fill-opacity=".2"/><rect x="5" y="19" width="38" height="19" rx="6" fill="url(#tpg-dark)" stroke="#9ca3af" stroke-width=".9"/><path fill="url(#tpg-metal)" stroke="#8b95a5" stroke-width=".8" stroke-linejoin="round" d="M5 22c0-6 4-11 9-11h20c5 0 9 5 9 11z"/><circle cx="24" cy="17" r="2.600" fill="#6b7280" fill-opacity=".55"/><path fill="none" stroke="#e5e7eb" stroke-opacity=".4" stroke-width="1.200" stroke-linecap="round" d="M11 26h26"/><circle cx="24" cy="32" r="1.800" fill="#4ade80"/><path stroke="#6b7280" stroke-width="1.600" stroke-linecap="round" d="M33 32h5"/>"##,
        ),
        // A glass bulb on a screw base.
        Icon::Bulb => (
            "tpi-bulb",
            r##"<path fill="url(#tpg-glow)" stroke="#d97706" stroke-width=".8" stroke-linejoin="round" d="M24 4a12.500 12.500 0 0 0-6.500 23.200V31h13v-3.800A12.500 12.500 0 0 0 24 4z"/><path fill="none" stroke="#b45309" stroke-width="1.200" stroke-linecap="round" stroke-linejoin="round" d="M20 26l2-8 2 4 2-4 2 8"/><ellipse cx="19" cy="13" rx="3" ry="5" fill="#fff" fill-opacity=".5" transform="rotate(25 19 13)"/><rect x="17.500" y="31" width="13" height="4.500" rx="1.500" fill="url(#tpg-metal)" stroke="#8b95a5" stroke-width=".7"/><rect x="18.500" y="35.500" width="11" height="4" rx="1.500" fill="url(#tpg-metal)" stroke="#8b95a5" stroke-width=".7"/><path fill="url(#tpg-dark)" d="M21 39.500h6a3 3 0 0 1-6 0z"/>"##,
        ),
        // A round wall dial with a heat arc.
        Icon::Thermostat => (
            "tpi-thermostat",
            r##"<circle cx="24" cy="24" r="20" fill="url(#tpg-metal)" stroke="#8b95a5" stroke-width=".8"/><circle cx="24" cy="24" r="14.500" fill="url(#tpg-dark)" stroke="#6b7280" stroke-width=".7"/><path fill="none" stroke="#fb923c" stroke-width="3" stroke-linecap="round" d="M14.500 31.500A11 11 0 1 1 33.500 31.500"/><path stroke="#fff" stroke-width="2" stroke-linecap="round" d="M24 24l5-6"/><circle cx="24" cy="24" r="2.200" fill="#fff"/>"##,
        ),
        // A robot cleaner seen from above.
        Icon::Vacuum => (
            "tpi-vacuum",
            r##"<circle cx="24" cy="25" r="19.500" fill="url(#tpg-dark)" stroke="#9ca3af" stroke-width=".9"/><path fill="none" stroke="#e5e7eb" stroke-opacity=".55" stroke-width="1.600" stroke-linecap="round" d="M9.500 17A17 17 0 0 1 38.500 17"/><circle cx="24" cy="25" r="12.500" fill="none" stroke="#6b7280" stroke-width=".8"/><circle cx="24" cy="15.500" r="4.500" fill="url(#tpg-metal)" stroke="#8b95a5" stroke-width=".7"/><circle cx="24" cy="31" r="3.200" fill="#4ade80"/><circle cx="24" cy="31" r="3.200" fill="none" stroke="#e5e7eb" stroke-opacity=".6" stroke-width=".8"/>"##,
        ),
        // A smart-home bridge: a glossy square with a light ring.
        Icon::Hub => (
            "tpi-hub",
            r##"<rect x="7" y="9" width="34" height="32" rx="10" fill="url(#tpg-metal)" stroke="#8b95a5" stroke-width=".8"/><circle cx="24" cy="25" r="10" fill="url(#tpg-dark)"/><circle cx="24" cy="25" r="10" fill="none" stroke="#38bdf8" stroke-width="2.200"/><circle cx="24" cy="25" r="3.200" fill="#7dd3fc"/><path fill="none" stroke="#fff" stroke-opacity=".7" stroke-width="1.400" stroke-linecap="round" d="M13 14h8"/>"##,
        ),
        // A ceiling access point: a flat disc with a status light.
        Icon::AccessPoint => (
            "tpi-ap",
            r##"<ellipse cx="24" cy="42" rx="20" ry="3.500" fill="#000" fill-opacity=".2"/><path fill="url(#tpg-metal)" stroke="#8b95a5" stroke-width=".8" d="M4 24v6c0 7 8.500 11 20 11s20-4 20-11v-6z"/><path fill="#000" fill-opacity=".14" d="M4 30c0 7 8.500 11 20 11s20-4 20-11v-3c0 7-8.500 11-20 11S4 34 4 27z"/><ellipse cx="24" cy="24" rx="20" ry="12" fill="url(#tpg-puck)" stroke="#8b95a5" stroke-width=".8"/><ellipse cx="24" cy="24" rx="12.500" ry="7" fill="url(#tpg-puck)" stroke="#cbd5e1" stroke-width="1"/><path fill="none" stroke="#fff" stroke-opacity=".85" stroke-width="1.600" stroke-linecap="round" d="M9 20c3-4 8-6 14-6"/><ellipse cx="24" cy="25" rx="6.500" ry="3.200" fill="#38bdf8" fill-opacity=".3"/><ellipse cx="24" cy="25" rx="3.500" ry="1.800" fill="#38bdf8"/>"##,
        ),
        // A front-loading washing machine.
        Icon::Appliance => (
            "tpi-appliance",
            r##"<rect x="7" y="4" width="34" height="40" rx="5" fill="url(#tpg-metal)" stroke="#8b95a5" stroke-width=".8"/><path fill="none" stroke="#8b95a5" stroke-width=".8" d="M7 13h34"/><circle cx="14" cy="8.500" r="2.200" fill="#6b7280"/><rect x="29" y="6.500" width="8" height="4.500" rx="1.200" fill="url(#tpg-dark)"/><circle cx="24" cy="29" r="12" fill="url(#tpg-dark)" stroke="#6b7280" stroke-width="1.200"/><circle cx="24" cy="29" r="8.500" fill="url(#tpg-screen)"/><path fill="#fff" fill-opacity=".45" d="M18 27a7 7 0 0 1 8-4 9 9 0 0 0-8 4z"/>"##,
        ),
        // A smart lock: a padlock with a status light.
        Icon::Lock => (
            "tpi-lock",
            r##"<path fill="none" stroke="#cbd5e1" stroke-width="4.500" stroke-linecap="round" d="M15.500 22v-6.500a8.500 8.500 0 0 1 17 0V22"/><rect x="8" y="21" width="32" height="23" rx="6" fill="url(#tpg-dark)" stroke="#9ca3af" stroke-width=".9"/><circle cx="24" cy="30" r="3.500" fill="#e5e7eb"/><path fill="#e5e7eb" d="M22.500 31h3l1 6h-5z"/><circle cx="34" cy="26" r="1.500" fill="#4ade80"/>"##,
        ),
        // A temperature sensor: a blue tile with a thermometer.
        Icon::Sensor => (
            "tpi-sensor",
            r##"<rect x="7" y="7" width="34" height="34" rx="10" fill="url(#tpg-screen)" stroke="#93c5fd" stroke-width=".8"/><rect x="20.500" y="12" width="7" height="19" rx="3.500" fill="#fff"/><circle cx="24" cy="32.500" r="5.500" fill="#fff"/><rect x="22.800" y="19" width="2.400" height="13" rx="1.200" fill="#ef4444"/><circle cx="24" cy="32.500" r="3.400" fill="#ef4444"/>"##,
        ),
        // A single-board computer: a green board with a chip, a socket and a pin header.
        Icon::Board => (
            "tpi-board",
            r##"<rect x="4" y="9" width="40" height="31" rx="3.500" fill="url(#tpg-pcb)" stroke="#166534" stroke-width=".8"/><rect x="16" y="17" width="14" height="14" rx="1.500" fill="url(#tpg-dark)" stroke="#9ca3af" stroke-width=".7"/><rect x="34" y="13" width="10" height="11" rx="1" fill="url(#tpg-metal)" stroke="#8b95a5" stroke-width=".7"/><rect x="34" y="27" width="10" height="9" rx="1" fill="url(#tpg-metal)" stroke="#8b95a5" stroke-width=".7"/><path stroke="#fbbf24" stroke-width="1.600" stroke-dasharray="1.600 1.200" d="M8 13h22"/><circle cx="7.500" cy="36.500" r="1.400" fill="#dcfce7"/><circle cx="10.500" cy="36.500" r="1.100" fill="#fbbf24"/><circle cx="13.500" cy="36.500" r="1.100" fill="#4ade80"/>"##,
        ),
        // A desk phone with a handset and a keypad.
        Icon::DeskPhone => (
            "tpi-deskphone",
            r##"<path fill="url(#tpg-dark)" stroke="#9ca3af" stroke-width=".9" stroke-linejoin="round" d="M7 25h34l4 16H3z"/><path fill="url(#tpg-metal)" stroke="#8b95a5" stroke-width=".8" stroke-linejoin="round" d="M5 12a3 3 0 0 1 3-3h32a3 3 0 0 1 3 3v3a2.500 2.500 0 0 1-2.500 2.500h-4A2.500 2.500 0 0 1 34 15v-1H14v1a2.500 2.500 0 0 1-2.500 2.500h-4A2.500 2.500 0 0 1 5 15z"/><rect x="29" y="28" width="10" height="5" rx="1" fill="#4ade80" fill-opacity=".8"/><g fill="#e5e7eb"><circle cx="12" cy="30" r="1.300"/><circle cx="17" cy="30" r="1.300"/><circle cx="22" cy="30" r="1.300"/><circle cx="11" cy="35" r="1.300"/><circle cx="16.500" cy="35" r="1.300"/><circle cx="22" cy="35" r="1.300"/></g>"##,
        ),
        Icon::Printer => (
            "tpi-printer",
            "<path fill=\"#f3f4f6\" stroke=\"#8b95a5\" d=\"M13 4h22v14H13z\"/><rect x=\"3\" y=\"17\" width=\"42\" height=\"19\" rx=\"3\" fill=\"url(#tpg-metal)\"/><path fill=\"#f3f4f6\" stroke=\"#8b95a5\" d=\"M12 29h24v15H12z\"/><path stroke=\"#6b7280\" d=\"M16 34h16M16 38h12\"/><circle cx=\"39\" cy=\"22\" r=\"1.600\" fill=\"#4ade80\"/>",
        ),
        Icon::Device => (
            "tpi-device",
            "<path fill=\"none\" stroke=\"#38bdf8\" stroke-width=\"2.500\" stroke-linecap=\"round\" d=\"M15 15a13 13 0 0 1 18 0M19.500 20a7 7 0 0 1 9 0\"/><rect x=\"6\" y=\"26\" width=\"36\" height=\"15\" rx=\"4\" fill=\"url(#tpg-metal)\"/><circle cx=\"14\" cy=\"33.500\" r=\"2\" fill=\"#4ade80\"/><path stroke=\"#4b5563\" stroke-width=\"2\" stroke-linecap=\"round\" d=\"M26 33.500h10\"/>",
        ),
    }
}
