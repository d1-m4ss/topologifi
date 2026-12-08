//! Own drawings for every kind of device (48x48), and flat outline icons for
//! ports and radios. Nothing here is taken from a vendor.

use crate::tree::Icon;

/// Outline icons are drawn with the text colour of the theme.
pub fn is_outline(icon: Icon) -> bool {
    matches!(icon, Icon::Port | Icon::Wifi | Icon::Switch | Icon::Offline | Icon::Vpn | Icon::Containers)
}

/// What the owner may pick for a device.
pub const CHOICES: [Icon; 15] = [
    Icon::Computer, Icon::Laptop, Icon::Phone, Icon::Tablet, Icon::Reader, Icon::Screen, Icon::Server, Icon::Camera,
    Icon::Plug, Icon::Speaker, Icon::Watch, Icon::Console, Icon::Printer, Icon::Router, Icon::Device,
];

/// "phone" -> the phone picture.
pub fn by_name(name: &str) -> Option<Icon> {
    CHOICES.into_iter().find(|&icon| symbol(icon).0.strip_prefix("tpi-") == Some(name))
}

pub const GRADIENTS: &str = concat!(
    "<linearGradient id=\"tpg-screen\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"><stop offset=\"0\" stop-color=\"#38bdf8\"/><stop offset=\"1\" stop-color=\"#4f46e5\"/></linearGradient>",
    "<linearGradient id=\"tpg-wall\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"><stop offset=\"0\" stop-color=\"#f0abfc\"/><stop offset=\"1\" stop-color=\"#6366f1\"/></linearGradient>",
    "<linearGradient id=\"tpg-metal\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"0\" stop-color=\"#e5e7eb\"/><stop offset=\"1\" stop-color=\"#8b95a5\"/></linearGradient>",
    "<linearGradient id=\"tpg-dark\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"0\" stop-color=\"#4b5563\"/><stop offset=\"1\" stop-color=\"#1f2937\"/></linearGradient>",
);

/// Symbol id and its content.
pub fn symbol(icon: Icon) -> (&'static str, &'static str) {
    match icon {
        Icon::Port => ("tpi-port", "<path d=\"M3 6h18v10h-4v3H7v-3H3zM8 6v3M11 6v3M14 6v3M17 6v3\"/>"),
        Icon::Wifi => ("tpi-wifi", "<path d=\"M2 9a15 15 0 0 1 20 0M5.5 12.8a10 10 0 0 1 13 0M9 16.5a5 5 0 0 1 6 0M12 20h.01\"/>"),
        Icon::Switch => ("tpi-switch", "<path d=\"M2 8h20v8H2zM6 12h.01M10 12h.01M14 12h.01M18 12h.01\"/>"),
        Icon::Offline => ("tpi-offline", "<path d=\"M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18zM5.6 5.6l12.8 12.8\"/>"),
        Icon::Vpn => ("tpi-vpn", "<path d=\"M12 3l8 3v6c0 5-3.500 8-8 9c-4.500-1-8-4-8-9V6zM9 12l2.200 2.200L15.500 10\"/>"),
        Icon::Containers => ("tpi-containers", "<path d=\"M12 3l8 4.500v9L12 21l-8-4.500v-9zM4 7.500l8 4.500l8-4.500M12 12v9\"/>"),
        Icon::Internet => (
            "tpi-internet",
            "<circle cx=\"24\" cy=\"24\" r=\"22\" fill=\"#2563eb\"/><path fill=\"none\" stroke=\"#fff\" stroke-width=\"2\" d=\"M24 10a14 14 0 1 0 0 28a14 14 0 1 0 0-28zM10 24h28M24 10c8 8 8 20 0 28M24 10c-8 8-8 20 0 28\"/>",
        ),
        Icon::Router => (
            "tpi-router",
            "<path fill=\"url(#tpg-dark)\" stroke=\"#9ca3af\" stroke-width=\".7\" d=\"M5 8h3l1 20H6zM15 4h3v22h-3zM30 4h3v22h-3zM40 8h3l-1 20h-3z\"/><path fill=\"url(#tpg-metal)\" d=\"M9 25h30l6 9H3z\"/><rect x=\"3\" y=\"34\" width=\"42\" height=\"9\" rx=\"2\" fill=\"url(#tpg-dark)\" stroke=\"#9ca3af\" stroke-width=\".7\"/><path stroke=\"#4ade80\" stroke-width=\"2\" stroke-linecap=\"round\" d=\"M9 38.500h.01M14 38.500h.01M19 38.500h.01\"/><path fill=\"#0b0f19\" d=\"M26 36h4v4h-4zM32 36h4v4h-4zM38 36h4v4h-4z\"/>",
        ),
        Icon::Computer => (
            "tpi-computer",
            "<rect x=\"1\" y=\"9\" width=\"34\" height=\"25\" rx=\"2\" fill=\"url(#tpg-dark)\" stroke=\"#9ca3af\" stroke-width=\".7\"/><path fill=\"url(#tpg-screen)\" d=\"M3 11h30v20H3z\"/><path fill=\"url(#tpg-metal)\" d=\"M15 34h6l1 5h5v2H9v-2h5z\"/><rect x=\"37\" y=\"7\" width=\"10\" height=\"34\" rx=\"1.500\" fill=\"url(#tpg-dark)\" stroke=\"#9ca3af\" stroke-width=\".7\"/><path stroke=\"#9ca3af\" d=\"M39 12h6M39 15h6\"/><circle cx=\"42\" cy=\"35\" r=\"1.500\" fill=\"#38bdf8\"/>",
        ),
        Icon::Laptop => (
            "tpi-laptop",
            "<rect x=\"7\" y=\"9\" width=\"34\" height=\"25\" rx=\"2.500\" fill=\"url(#tpg-dark)\" stroke=\"#9ca3af\" stroke-width=\".7\"/><path fill=\"url(#tpg-wall)\" d=\"M9 11h30v21H9z\"/><path fill=\"#111827\" d=\"M20 11h8v2h-8z\"/><path fill=\"url(#tpg-metal)\" d=\"M2 34h44v2a3 3 0 0 1-3 3H5a3 3 0 0 1-3-3z\"/><path fill=\"#6b7280\" d=\"M19 34h10v1.500H19z\"/>",
        ),
        Icon::Phone => (
            "tpi-phone",
            "<rect x=\"12\" y=\"1\" width=\"24\" height=\"46\" rx=\"5.500\" fill=\"url(#tpg-dark)\" stroke=\"#9ca3af\" stroke-width=\".9\"/><rect x=\"14\" y=\"3\" width=\"20\" height=\"42\" rx=\"4\" fill=\"url(#tpg-wall)\"/><rect x=\"20\" y=\"5\" width=\"8\" height=\"2.800\" rx=\"1.400\" fill=\"#0b0f19\"/><path stroke=\"#fff\" stroke-width=\"1.200\" stroke-linecap=\"round\" d=\"M20 42h8\"/>",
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
