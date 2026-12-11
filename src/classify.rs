//! Guesses the kind of a device from its name, connectivity, and address count.

use crate::tree::Icon;

/// A picture from the host name; `addresses` is the number of IPv4 addresses.
pub fn guess_icon(name: &str, wireless: bool, addresses: usize) -> Icon {
    let n = name.to_ascii_lowercase().replace([' ', '_'], "-");
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    // Short words only count whole: "ipc-1234" is an IP camera, not a PC.
    let word = |list: &[&str]| n.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| list.contains(&w));
    // "nas" is a word of its own or one of a few usual compounds, never inside "anastasia".
    let nas = n.split(|c: char| !c.is_ascii_alphabetic()).any(|w| {
        matches!(w, "nas" | "homenas" | "mynas" | "nasbox" | "nasserver" | "officenas" | "backupnas" | "medianas" | "filenas")
    });
    // "m3pro", "m2max": Apple laptops named after their chip.
    let chip = n.starts_with('m') && n.chars().nth(1).is_some_and(|c| c.is_ascii_digit()) && (n.ends_with("pro") || n.ends_with("max"));
    if has(&["applewatch", "apple-watch", "galaxywatch", "galaxy-watch", "smartwatch", "amazfit"]) || word(&["watch"]) {
        Icon::Watch
    } else if has(&["ipad", "tablet", "galaxy-tab"]) {
        Icon::Tablet
    } else if has(&["kindle", "kobo", "pocketbook"]) {
        Icon::Reader
    } else if has(&["homepod", "sonos", "speaker", "alexa", "nest-audio"]) || word(&["echo"]) {
        Icon::Speaker
    } else if has(&["iphone"]) {
        Icon::Iphone
    } else if has(&["landline", "analog-phone"]) {
        Icon::Landline
    } else if has(&["voip", "yealink", "grandstream", "polycom", "snom", "fanvil", "deskphone", "desk-phone"]) || word(&["sip"]) {
        Icon::DeskPhone
    } else if has(&["appletv", "apple-tv", "chromecast", "firetv", "fire-tv", "roku", "mibox", "shield"]) || word(&["kodi"]) {
        Icon::Streamer
    } else if word(&["tv"]) || has(&["smarttv", "androidtv", "bravia", "webos"]) {
        Icon::Screen
    // "Galaxy-Book", "Pixelbook" are laptops, not phones.
    } else if has(&["galaxy-book", "galaxybook", "magicbook", "redmibook", "pixelbook", "chromebook"]) {
        Icon::Laptop
    } else if (has(&["phone"]) && !has(&["headphone", "phonetic", "microphone", "telephone"]))
        || has(&["pixel", "galaxy", "android", "redmi", "oneplus", "poco"])
        || word(&["honor"])
    {
        Icon::Phone
    } else if has(&["indoor-cam", "indoorcam", "webcam", "babycam", "baby-cam", "petcam"]) {
        Icon::IndoorCamera
    } else if has(&["camera", "ipcam", "doorbell", "hikvision", "dahua", "reolink"]) || word(&["cam", "ipc"]) {
        Icon::Camera
    } else if has(&["smartplug"]) || word(&["plug"]) {
        Icon::Plug
    } else if has(&["bulb", "yeelight", "lifx"]) || word(&["lamp", "light", "wiz"]) {
        Icon::Bulb
    } else if has(&["tasmota", "shelly", "sonoff", "smartplug", "esp32", "esp8266", "espressif", "tuya"]) || word(&["plug", "esp"]) {
        Icon::Plug
    } else if has(&["playstation", "xbox", "nintendo", "steamdeck"]) || word(&["ps4", "ps5"]) {
        Icon::Console
    } else if has(&["printer", "laserjet", "epson"]) {
        Icon::Printer
    // A computer by name stays one, whatever else the name mentions ("boiler-room-pc").
    } else if chip || has(&["macbook", "laptop", "thinkpad", "notebook"]) {
        Icon::Laptop
    } else if word(&["pc"]) {
        Icon::Computer
    } else if has(&["thermostat", "ecobee", "boiler"]) || word(&["tado"]) {
        Icon::Thermostat
    } else if has(&["vacuum", "roomba", "roborock", "ecovacs", "deebot", "viomi"]) || word(&["dreame"]) {
        Icon::Vacuum
    } else if has(&["homeassistant", "home-assistant", "homebridge", "smartthings", "zigbee", "zwave", "z-wave", "conbee", "deconz", "tradfri", "hubitat"]) || word(&["hub", "hass"]) || has(&["hue-bridge", "philips-hue"]) {
        Icon::Hub
    } else if has(&["access-point", "accesspoint", "unifi-ap", "uap-", "extender", "repeater"]) || word(&["ap", "deco", "eero", "orbi", "mesh"]) {
        Icon::AccessPoint
    } else if has(&["fridge", "refrigerator"]) {
        Icon::Fridge
    } else if has(&["washer", "washing", "dryer", "dishwasher", "miele", "electrolux", "whirlpool", "thinq"]) || word(&["oven"]) {
        Icon::Appliance
    } else if has(&["smartlock", "smart-lock", "doorlock", "door-lock", "nuki"]) || word(&["lock", "yale"]) {
        Icon::Lock
    } else if has(&["sensor", "thermometer", "aqara", "airthings", "weather", "co2"]) {
        Icon::Sensor
    } else if has(&["raspberry", "orangepi", "odroid", "jetson", "beaglebone", "armbian", "pihole", "pi-hole"]) || word(&["rpi", "rpi3", "rpi4", "rpi5", "pi", "pi3", "pi4", "pi5"]) {
        Icon::Board
    // "dmitrys-air" is a MacBook Air; an air purifier or "chair" is not.
    } else if n.ends_with("-air") && !has(&["philips", "daikin", "dyson", "purif", "cool", "fresh"]) {
        Icon::Laptop
    } else if has(&["imac", "macmini", "mac-mini", "macstudio", "mac-studio", "macpro", "mac-pro", "desktop"]) || word(&["mac"]) || n.ends_with("mac") {
        Icon::Computer
    // "kitchentv", "tvroom", but not "matvey".
    } else if n.starts_with("tv") || n.ends_with("tv") {
        Icon::Screen
    // A wired host with a handful of addresses runs containers or VMs.
    } else if nas || has(&["server", "synology", "unraid", "truenas", "proxmox", "qnap"]) || (!wireless && addresses > 3) {
        Icon::Server
    } else if wireless {
        Icon::Device
    } else {
        Icon::Computer
    }
}
