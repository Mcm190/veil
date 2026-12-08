//! Tests for the Linux and macOS firewall readers, on sample output.

use super::*;

/// A host with its own rendezvous and forwarder on fixed port `call`.
fn own(call: u16) -> Ports {
    Ports::for_host(call, false, false)
}

#[test]
fn the_ports_match_the_hosts_own_choice() {
    assert_eq!(needed(own(7710)), 7710..=7712);
    assert_eq!(needed(own(65533)), 65533..=65535);
    // `next_port(65534, 2)` is 0: the forwarder takes any free port, which no range names.
    assert_eq!(needed(own(65534)), 65534..=65535);
    assert_eq!(needed(own(65535)), 65535..=65535);
    assert_eq!(needed(own(0)), ANY_PORT);
    // A rendezvous from Settings: no helpers of its own. A forwarder only: the rendezvous.
    assert_eq!(needed(Ports::for_host(7710, true, false)), 7710..=7710);
    assert_eq!(needed(Ports::for_host(7710, true, true)), 7710..=7710);
    assert_eq!(needed(Ports::for_host(7710, false, true)), 7710..=7711);
}

#[test]
fn ranges_together_cover_the_needed_ports() {
    let n = 7710..=7712;
    assert!(covers([7710..=7710, 7711..=7711, 7712..=7712], &n));
    assert!(covers([7712..=7720, 7700..=7711], &n));
    assert!(!covers([7710..=7710, 7712..=7712], &n), "7711 missing");
    assert!(!covers([], &n));
    assert!(covers(std::iter::once(0..=u16::MAX), &ANY_PORT));
}

#[test]
fn ufw_blocks_only_when_enabled_and_dropping() {
    let on = "# comment\nENABLED=yes\nLOGLEVEL=low\n";
    let drop = "DEFAULT_INPUT_POLICY=\"DROP\"\nDEFAULT_OUTPUT_POLICY=\"ACCEPT\"\n";
    assert!(ufw_blocks(on, drop));
    assert!(ufw_blocks(on, ""), "ufw's own default drops");
    assert!(!ufw_blocks(on, "DEFAULT_INPUT_POLICY=\"ACCEPT\"\n"));
    assert!(!ufw_blocks("ENABLED=no\n", drop));
    assert!(!ufw_blocks("", drop), "not installed");
}

#[test]
fn ufw_rules_that_let_the_call_in() {
    let n = needed(own(7710));
    let ranged = "*filter\n### RULES ###\n\n\
        ### tuple ### allow udp 7710:7712 0.0.0.0/0 any 0.0.0.0/0 in\n\
        -A ufw-user-input -p udp --dport 7710:7712 -j ACCEPT\n";
    assert_eq!(ufw_rules(ranged, &n), UfwRules::Allow);
    let listed = "### tuple ### allow udp 7710,7711 0.0.0.0/0 any 0.0.0.0/0 in\n\
        ### tuple ### allow any 7712 ::/0 any ::/0 in\n";
    assert_eq!(ufw_rules(listed, &n), UfwRules::Allow);
    // `sudo ufw allow 7710:7712/udp comment veil`, and a logged rule.
    let commented = "### tuple ### allow udp 7710:7712 0.0.0.0/0 any 0.0.0.0/0 in comment=7665696c\n";
    assert_eq!(ufw_rules(commented, &n), UfwRules::Allow);
    let logged = "### tuple ### allow_log udp 7710:7712 0.0.0.0/0 any 0.0.0.0/0 in\n";
    assert_eq!(ufw_rules(logged, &n), UfwRules::Allow);
    let log_all = "### tuple ### limit_log-all udp 7710:7712 0.0.0.0/0 any 0.0.0.0/0 in comment=6869\n";
    assert_eq!(ufw_rules(log_all, &n), UfwRules::Allow);
    assert_eq!(ufw_rules("", &n), UfwRules::Block);
}

#[test]
fn scoped_ufw_rules_may_or_may_not_let_guests_in() {
    let n = needed(own(7710));
    for scoped in [
        "### tuple ### allow udp 7710:7712 0.0.0.0/0 any 0.0.0.0/0 in_wlan0\n",
        "### tuple ### allow udp 7710:7712 192.168.1.20 any 0.0.0.0/0 in\n",
        "### tuple ### allow udp 7710:7712 0.0.0.0/0 any 192.168.1.0/24 in\n",
        "### tuple ### allow udp 7710:7712 127.0.0.1 any 0.0.0.0/0 in\n",
        "### tuple ### allow udp 7710:7712 0.0.0.0/0 any 0.0.0.0/0 in_lo\n",
        "### tuple ### allow udp 7711 0.0.0.0/0 any 0.0.0.0/0 in\n",
    ] {
        assert_eq!(ufw_rules(scoped, &n), UfwRules::Maybe, "{scoped}");
    }
    for other in [
        "### tuple ### allow tcp 22 0.0.0.0/0 any 0.0.0.0/0 OpenSSH - in\n",
        "### tuple ### allow tcp 7710:7712 0.0.0.0/0 any 0.0.0.0/0 in\n",
        "### tuple ### deny udp 7710:7712 0.0.0.0/0 any 0.0.0.0/0 in\n",
        "### tuple ### allow udp 9000 0.0.0.0/0 any 0.0.0.0/0 in_wlan0\n",
    ] {
        assert_eq!(ufw_rules(other, &n), UfwRules::Block, "{other}");
    }
}

const WORKSTATION: &str = "FedoraWorkstation (default, active)\n  target: default\n  \
    interfaces: wlp2s0\n  services: dhcpv6-client mdns samba-client ssh\n  \
    ports: 1025-65535/udp 1025-65535/tcp\n  protocols: \n";
const PUBLIC: &str = "public (active)\n  target: default\n  services: ssh dhcpv6-client\n  \
    ports: 7710/udp 7711/tcp\n";

#[test]
fn firewalld_lets_in_what_its_zone_ports_cover() {
    let any = needed(own(0));
    assert_eq!(firewalld_allows(WORKSTATION, &any), ("FedoraWorkstation".into(), true));
    assert!(firewalld_allows(WORKSTATION, &needed(own(7710))).1);
    assert!(!firewalld_allows(PUBLIC, &needed(own(7710))).1, "7711-7712/udp are missing");
    assert!(firewalld_allows(PUBLIC, &needed(Ports::for_host(7710, true, false))).1);
    assert!(!firewalld_allows(PUBLIC, &any).1);
    let open = "trusted (active)\n  target: ACCEPT\n  ports: \n";
    assert_eq!(firewalld_allows(open, &any), ("trusted".into(), true));
    assert!(firewalld_allows("work\n  ports: 7700-7800/udp\n", &needed(own(7710))).1);
    let one_by_one = "public\n  ports: 7710/udp 7711/udp 7712/udp\n";
    assert!(firewalld_allows(one_by_one, &needed(own(7710))).1);
}

#[test]
fn the_mac_firewall_warns_only_on_answers_it_knows() {
    const APP: &str = "/Applications/Veil.app";
    let on = "Firewall is enabled. (State = 1)\n";
    let off = "Firewall is disabled. (State = 0)\n";
    let all_off = "Firewall has block all state set to disabled.\n";
    assert_eq!(mac_blocker(off, "Block all ENABLED!", "blocked", APP), None);
    assert_eq!(mac_blocker(on, "Block all ENABLED!", "", APP), Some(Blocker::MacBlockAll));
    assert_eq!(
        mac_blocker(on, "Firewall is set to block all non-essential incoming connections", "", APP),
        Some(Blocker::MacBlockAll)
    );
    let blocked = "The application /Applications/Veil.app is blocked from incoming connections.";
    assert_eq!(mac_blocker(on, all_off, blocked, APP), Some(Blocker::MacBlocked));
    let fine = "The application /Applications/Veil.app is permitted to receive incoming connections.";
    assert_eq!(mac_blocker(on, all_off, fine, APP), None);
    assert_eq!(mac_blocker(on, "Block all DISABLED!", "", APP), None, "not listed yet");
    assert_eq!(mac_blocker(on, all_off, "something new", APP), None, "unrecognised");
    let path = "/Users/jo/blocked/Veil.app";
    let fine = format!("The application {path} is permitted to receive incoming connections.");
    assert_eq!(mac_blocker(on, all_off, &fine, path), None, "only the words after the path");
}

#[test]
fn the_guide_names_the_exact_ports_and_no_placeholders() {
    let g = guide(&Blocker::Ufw { sure: false }, own(7710));
    assert_eq!(g.command.as_deref(), Some("sudo ufw allow 7710:7712/udp"));
    assert!(g.text.contains("unless you have already allowed"), "{}", g.text);
    assert_eq!(guide(&Blocker::Ufw { sure: true }, own(7710)).note, "Your firewall blocks guests");
    assert_eq!(guide(&Blocker::Ufw { sure: false }, own(7710)).note, "Your firewall may block guests");
    let one = guide(&Blocker::Ufw { sure: true }, Ports::for_host(7710, true, false));
    assert_eq!(one.command.as_deref(), Some("sudo ufw allow 7710/udp"));
    assert!(one.text.contains("UDP port 7710 "), "{}", one.text);
    let g = guide(&Blocker::Firewalld { zone: "public".into() }, own(7710));
    assert!(g.command.unwrap_or_default().contains("--zone=public --add-port=7710-7712/udp"));
    let g = guide(&Blocker::Ufw { sure: false }, own(0));
    assert_eq!(g.command, None);
    assert!(g.text.contains("fixed port") && !g.text.contains("PORT"), "{}", g.text);
    let top = guide(&Blocker::Ufw { sure: false }, own(65534));
    assert_eq!(top.command.as_deref(), Some("sudo ufw allow 65534:65535/udp"));
    assert_eq!(guide(&Blocker::MacBlocked, own(7710)).command, None);
}
