//! "Add server": a catalog of ready-made servers.
//!
//! Each template is a compose file written by us (never taken from the
//! frontend), with `${VAR}` placeholders that docker compose fills from a
//! private `.env` next to it. The user's answers are validated per field before
//! they go into `.env`. Adding checks the stack name and host ports first.
//! Removing stops the stack and moves its folder to /opt/homelab/.trash/
//! (dot-folders are skipped by nightly backups and alerts), so nothing is lost.

use std::collections::HashMap;

use serde::Serialize;

use crate::docker::is_valid_id;
use crate::ssh;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Input {
    key: &'static str,
    label: &'static str,
    /// text | password | number | path
    kind: &'static str,
    default: &'static str,
    /// Empty password/text allowed?
    optional: bool,
    help: &'static str,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Port {
    port: u16,
    proto: &'static str,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Template {
    id: &'static str,
    name: &'static str,
    /// game | app
    category: &'static str,
    description: &'static str,
    /// Rough memory needed, in GB.
    memory_gb: f32,
    ports: Vec<Port>,
    inputs: Vec<Input>,
    /// Shown after it's added: how to connect.
    connect: &'static str,
    #[serde(skip)]
    compose: &'static str,
}

const fn p(port: u16, proto: &'static str) -> Port {
    Port { port, proto }
}
const fn input(key: &'static str, label: &'static str, kind: &'static str, default: &'static str, optional: bool, help: &'static str) -> Input {
    Input { key, label, kind, default, optional, help }
}

pub fn templates() -> Vec<Template> {
    let mut all = vec![
        // ------------------------------------------------------------ games
        Template {
            id: "valheim",
            name: "Valheim",
            category: "game",
            description: "Viking survival co-op. Dedicated server with automatic updates and backups of the world.",
            memory_gb: 4.0,
            ports: vec![p(2456, "udp"), p(2457, "udp")],
            inputs: vec![
                input("SERVER_NAME", "Server name", "text", "Homelab Valheim", false, "Shown in the server list."),
                input("WORLD_NAME", "World name", "text", "Dedicated", false, "Letters and numbers. A new world is made if it doesn't exist."),
                input("SERVER_PASS", "Password", "password", "", false, "At least 5 characters, and not part of the server name (Valheim's rule)."),
            ],
            connect: "In Valheim: Join game → Add server → 192.168.1.50:2456, then enter the password.",
            compose: r###"name: valheim
services:
  valheim:
    image: lloesche/valheim-server:latest
    container_name: valheim
    environment:
      SERVER_NAME: "${SERVER_NAME}"
      WORLD_NAME: "${WORLD_NAME}"
      SERVER_PASS: "${SERVER_PASS}"
      SERVER_PUBLIC: "false"
      TZ: Europe/London
    ports:
      - "2456-2457:2456-2457/udp"
    volumes:
      - ./config:/config
      - ./data:/opt/valheim
    cap_add:
      - sys_nice
    mem_limit: 6g
    stop_grace_period: 2m
    restart: unless-stopped
    labels:
      homelab.name: "Valheim"
      homelab.backup: "/config"
"###,
        },
        Template {
            id: "palworld",
            name: "Palworld",
            category: "game",
            description: "Creature-collecting survival. Heavy on memory: plan for 8 GB or more.",
            memory_gb: 10.0,
            ports: vec![p(8211, "udp"), p(27015, "udp")],
            inputs: vec![
                input("SERVER_NAME", "Server name", "text", "Homelab Palworld", false, ""),
                input("SERVER_PASSWORD", "Password", "password", "", true, "Leave empty for no password."),
                input("PLAYERS", "Max players", "number", "8", false, "1 to 32."),
                input("ADMIN_PASSWORD", "Admin password", "password", "", true, "For in-game admin commands. Leave empty to generate one."),
            ],
            connect: "In Palworld: Join Multiplayer Game → enter 192.168.1.50:8211 at the bottom → Connect.",
            compose: r###"name: palworld
services:
  palworld:
    image: thijsvanloef/palworld-server-docker:latest
    container_name: palworld
    environment:
      PUID: "1000"
      PGID: "1000"
      PORT: "8211"
      PLAYERS: "${PLAYERS}"
      MULTITHREADING: "true"
      SERVER_NAME: "${SERVER_NAME}"
      SERVER_PASSWORD: "${SERVER_PASSWORD}"
      ADMIN_PASSWORD: "${ADMIN_PASSWORD}"
      COMMUNITY: "false"
      RCON_ENABLED: "true"
      TZ: Europe/London
    ports:
      - "8211:8211/udp"
      - "27015:27015/udp"
    volumes:
      - ./palworld:/palworld
    mem_limit: 12g
    stop_grace_period: 1m
    restart: "no"
    labels:
      homelab.name: "Palworld"
      homelab.backup: "/palworld/Pal/Saved"
"###,
        },
        Template {
            id: "factorio",
            name: "Factorio",
            category: "game",
            description: "Factory-building. Light on memory; makes a new map on first start.",
            memory_gb: 1.5,
            ports: vec![p(34197, "udp"), p(27015, "tcp")],
            inputs: vec![],
            connect: "In Factorio: Multiplayer → Connect to address → 192.168.1.50. Settings are in /opt/homelab/factorio/data/config.",
            compose: r###"name: factorio
services:
  factorio:
    image: factoriotools/factorio:stable
    container_name: factorio
    ports:
      - "34197:34197/udp"
      - "27015:27015/tcp"
    volumes:
      - ./data:/factorio
    mem_limit: 3g
    stop_grace_period: 1m
    restart: unless-stopped
    labels:
      homelab.name: "Factorio"
      homelab.backup: "/factorio/saves /factorio/config /factorio/mods"
"###,
        },
        Template {
            id: "paper",
            name: "Minecraft (Paper)",
            category: "game",
            description: "A plugin-friendly Minecraft server (latest version, no mods). Anyone with normal Minecraft can join.",
            memory_gb: 3.0,
            ports: vec![p(25565, "tcp")],
            inputs: vec![
                input("MOTD", "Message of the day", "text", "Homelab Paper server", false, ""),
                input("MAX_PLAYERS", "Max players", "number", "10", false, "1 to 100."),
                input("SEED", "World seed", "text", "", true, "Leave empty for a random world."),
            ],
            connect: "In Minecraft (latest version): Multiplayer → Add Server → 192.168.1.50.",
            compose: r###"name: paper
services:
  paper:
    image: itzg/minecraft-server:latest
    container_name: paper
    environment:
      EULA: "TRUE"
      TYPE: PAPER
      VERSION: LATEST
      MEMORY: 2G
      MOTD: "${MOTD}"
      MAX_PLAYERS: "${MAX_PLAYERS}"
      SEED: "${SEED}"
      TZ: Europe/London
    ports:
      - "25565:25565"
    volumes:
      - ./data:/data
    mem_limit: 3g
    stop_grace_period: 2m
    tty: true
    stdin_open: true
    restart: "no"
    labels:
      homelab.name: "Minecraft (Paper)"
      homelab.backup: "/data"
"###,
        },
        Template {
            id: "bedrock",
            name: "Minecraft Bedrock",
            category: "game",
            description: "Minecraft for consoles, phones, tablets and the Windows edition. Survival, normal difficulty.",
            memory_gb: 1.5,
            ports: vec![p(19132, "udp")],
            inputs: vec![
                input("SERVER_NAME", "Server name", "text", "Homelab Bedrock", false, ""),
                input("MAX_PLAYERS", "Max players", "number", "10", false, "1 to 100."),
            ],
            connect: "In Minecraft (Bedrock): Play → Servers → Add Server → address 192.168.1.50, port 19132.",
            compose: r###"name: bedrock
services:
  bedrock:
    image: itzg/minecraft-bedrock-server:latest
    container_name: bedrock
    environment:
      EULA: "TRUE"
      SERVER_NAME: "${SERVER_NAME}"
      MAX_PLAYERS: "${MAX_PLAYERS}"
      GAMEMODE: survival
      DIFFICULTY: normal
      TZ: Europe/London
    ports:
      - "19132:19132/udp"
    volumes:
      - ./data:/data
    mem_limit: 2g
    stop_grace_period: 1m
    tty: true
    stdin_open: true
    restart: unless-stopped
    labels:
      homelab.name: "Minecraft Bedrock"
      homelab.backup: "/data/worlds /data/server.properties /data/allowlist.json /data/permissions.json"
"###,
        },
        Template {
            id: "satisfactory",
            name: "Satisfactory",
            category: "game",
            description: "Co-op factory building in 3D. Needs a lot of memory: plan for 8 GB or more.",
            memory_gb: 8.0,
            ports: vec![p(7778, "udp"), p(7778, "tcp"), p(8888, "tcp")],
            inputs: vec![
                input("MAXPLAYERS", "Max players", "number", "4", false, "1 to 8 works best."),
            ],
            connect: "In Satisfactory: Server Manager → Add Server → address 192.168.1.50, port 7778. The first person to connect claims it and picks the admin password.",
            compose: r###"name: satisfactory
services:
  satisfactory:
    image: wolveix/satisfactory-server:latest
    container_name: satisfactory
    hostname: satisfactory-server
    environment:
      MAXPLAYERS: "${MAXPLAYERS}"
      SERVERGAMEPORT: "7778"
      PUID: "1000"
      PGID: "1000"
      STEAMBETA: "false"
      TZ: Europe/London
    ports:
      - "7778:7778/udp"
      - "7778:7778/tcp"
      - "8888:8888/tcp"
    volumes:
      - ./config:/config
    mem_limit: 12g
    stop_grace_period: 1m
    restart: "no"
    labels:
      homelab.name: "Satisfactory"
      homelab.backup: "/config/saved"
"###,
        },
        Template {
            id: "zomboid",
            name: "Project Zomboid",
            category: "game",
            description: "Zombie survival sandbox. Build, loot and survive together for as long as you can.",
            memory_gb: 4.0,
            ports: vec![p(16261, "udp"), p(16262, "udp")],
            inputs: vec![
                input("SERVER_NAME", "World name", "text", "homelab", false, "Letters and numbers only; it's the save's name."),
                input("SERVER_PASSWORD", "Password", "password", "", true, "Leave empty for no password."),
                input("MAX_PLAYERS", "Max players", "number", "8", false, "1 to 32."),
                input("ADMIN_PASSWORD", "Admin password", "password", "", true, "For the in-game admin account (user: admin). Leave empty to generate one; it's saved in /opt/homelab/zomboid/.env."),
            ],
            connect: "In Project Zomboid: Join → add 192.168.1.50, port 16261, with any username. The first start downloads the game, so give it a few minutes.",
            compose: r###"name: zomboid
services:
  zomboid:
    image: renegademaster/zomboid-dedicated-server:latest
    container_name: zomboid
    environment:
      SERVER_NAME: "${SERVER_NAME}"
      SERVER_PASSWORD: "${SERVER_PASSWORD}"
      MAX_PLAYERS: "${MAX_PLAYERS}"
      ADMIN_USERNAME: admin
      ADMIN_PASSWORD: "${ADMIN_PASSWORD}"
      MAX_RAM: 4096m
      PUBLIC_SERVER: "false"
      PAUSE_ON_EMPTY: "true"
      TZ: Europe/London
    ports:
      - "16261:16261/udp"
      - "16262:16262/udp"
    volumes:
      - ./server:/home/steam/ZomboidDedicatedServer
      - ./data:/home/steam/Zomboid
    mem_limit: 6g
    stop_grace_period: 1m
    restart: "no"
    labels:
      homelab.name: "Project Zomboid"
      homelab.backup: "/home/steam/Zomboid"
"###,
        },
        Template {
            id: "enshrouded",
            name: "Enshrouded",
            category: "game",
            description: "Survival and building in a fog-covered fantasy world, up to 16 players.",
            memory_gb: 6.0,
            ports: vec![p(15636, "udp"), p(15637, "udp")],
            inputs: vec![
                input("SERVER_NAME", "Server name", "text", "Homelab Enshrouded", false, "You find the server by this name in the game."),
                input("SERVER_PASSWORD", "Password", "password", "", true, "Leave empty for no password."),
                input("SERVER_SLOTS", "Max players", "number", "8", false, "1 to 16."),
            ],
            connect: "In Enshrouded: Play → Join → search for your server name (on the home network it also shows under LAN). The first start downloads the game.",
            compose: r###"name: enshrouded
services:
  enshrouded:
    image: sknnr/enshrouded-dedicated-server:latest
    container_name: enshrouded
    environment:
      SERVER_NAME: "${SERVER_NAME}"
      SERVER_PASSWORD: "${SERVER_PASSWORD}"
      SERVER_SLOTS: "${SERVER_SLOTS}"
      GAME_PORT: "15636"
      QUERY_PORT: "15637"
      SERVER_IP: 0.0.0.0
      TZ: Europe/London
    ports:
      - "15636-15637:15636-15637/udp"
    volumes:
      - enshrouded-data:/home/steam/enshrouded/savegame
    mem_limit: 8g
    stop_grace_period: 1m
    restart: "no"
    labels:
      homelab.name: "Enshrouded"
      homelab.backup: "/home/steam/enshrouded/savegame"
volumes:
  enshrouded-data:
"###,
        },
        Template {
            id: "vrising",
            name: "V Rising",
            category: "game",
            description: "Vampire survival: build a castle, hunt bosses and raid (or don't) with friends.",
            memory_gb: 5.0,
            ports: vec![p(9876, "udp"), p(9877, "udp")],
            inputs: vec![
                input("SERVERNAME", "Server name", "text", "Homelab V Rising", false, ""),
                input("WORLDNAME", "World name", "text", "world1", false, "Letters and numbers. A new world is made if it doesn't exist."),
            ],
            connect: "In V Rising: Play → Online Play → Direct Connect → 192.168.1.50:9876. Server settings are in /opt/homelab/vrising/persistentdata/Settings.",
            compose: r###"name: vrising
services:
  vrising:
    image: trueosiris/vrising:latest
    container_name: vrising
    environment:
      SERVERNAME: "${SERVERNAME}"
      WORLDNAME: "${WORLDNAME}"
      TZ: Europe/London
    ports:
      - "9876:9876/udp"
      - "9877:9877/udp"
    volumes:
      - ./server:/mnt/vrising/server
      - ./persistentdata:/mnt/vrising/persistentdata
    mem_limit: 7g
    stop_grace_period: 1m
    restart: "no"
    labels:
      homelab.name: "V Rising"
      homelab.backup: "/mnt/vrising/persistentdata"
"###,
        },
        Template {
            id: "corekeeper",
            name: "Core Keeper",
            category: "game",
            description: "Cosy underground mining and crafting, up to 8 players. Light on memory, no router setup needed.",
            memory_gb: 1.5,
            ports: vec![],
            inputs: vec![
                input("WORLD_NAME", "World name", "text", "Homelab", false, ""),
                input("MAX_PLAYERS", "Max players", "number", "8", false, "1 to 8."),
            ],
            connect: "In Core Keeper: Join Game → paste the Game ID. Find it in the server's Logs tab, or in /opt/homelab/corekeeper/data/GameID.txt. It works from anywhere, no address needed.",
            compose: r###"name: corekeeper
services:
  corekeeper:
    image: escaping/core-keeper-dedicated:latest
    container_name: corekeeper
    environment:
      WORLD_INDEX: "0"
      WORLD_NAME: "${WORLD_NAME}"
      MAX_PLAYERS: "${MAX_PLAYERS}"
      TZ: Europe/London
    volumes:
      - ./files:/home/steam/core-keeper-dedicated
      - ./data:/home/steam/core-keeper-data
    mem_limit: 3g
    stop_grace_period: 1m
    restart: unless-stopped
    labels:
      homelab.name: "Core Keeper"
      homelab.backup: "/home/steam/core-keeper-data"
"###,
        },
        Template {
            id: "sevendays",
            name: "7 Days to Die",
            category: "game",
            description: "Zombie survival with crafting and base building; every 7th night a horde attacks.",
            memory_gb: 8.0,
            ports: vec![p(26900, "tcp"), p(26900, "udp"), p(26901, "udp"), p(26902, "udp")],
            inputs: vec![],
            connect: "In 7 Days to Die: Join a Game → Connect to IP → 192.168.1.50, port 26900. The first start downloads about 15 GB. Server name, password and world settings are in /opt/homelab/sevendays/server/sdtdserver.xml.",
            compose: r###"name: sevendays
services:
  sevendays:
    image: vinanrra/7dtd-server:latest
    container_name: sevendays
    environment:
      START_MODE: "1"
      VERSION: stable
      PUID: "1000"
      PGID: "1000"
      TimeZone: Europe/London
      TEST_ALERT: "NO"
      UPDATE_MODS: "NO"
      BACKUP: "NO"
      MONITOR: "NO"
    ports:
      - "26900:26900/tcp"
      - "26900-26902:26900-26902/udp"
    volumes:
      - ./server:/home/sdtdserver/serverfiles
      - ./saves:/home/sdtdserver/.local/share/7DaysToDie
      - ./lgsm:/home/sdtdserver/lgsm/config-lgsm/sdtdserver
      - ./logs:/home/sdtdserver/log
    mem_limit: 10g
    stop_grace_period: 1m
    restart: "no"
    labels:
      homelab.name: "7 Days to Die"
      homelab.backup: "/home/sdtdserver/.local/share/7DaysToDie"
"###,
        },
        Template {
            id: "cs2",
            name: "Counter-Strike 2",
            category: "game",
            description: "A private CS2 server for matches with friends. The first start downloads about 60 GB.",
            memory_gb: 3.0,
            ports: vec![p(27015, "tcp"), p(27015, "udp"), p(27020, "udp")],
            inputs: vec![
                input("SERVER_NAME", "Server name", "text", "Homelab CS2", false, ""),
                input("SERVER_PASSWORD", "Password", "password", "", true, "Leave empty for no password."),
                input("MAX_PLAYERS", "Max players", "number", "10", false, "1 to 64."),
                input("ADMIN_PASSWORD", "RCON password", "password", "", true, "For remote admin commands. Leave empty to generate one."),
                input("SRCDS_TOKEN", "Steam server token", "password", "", true, "Only needed for friends over the internet: make one at steamcommunity.com/dev/managegameservers (app 730)."),
            ],
            connect: "In CS2: enable the developer console in Settings, press ~ and type: connect 192.168.1.50:27015 (add ; password yourpassword if you set one).",
            compose: r###"name: cs2
services:
  cs2:
    image: joedwards32/cs2:latest
    container_name: cs2
    environment:
      CS2_SERVERNAME: "${SERVER_NAME}"
      CS2_PW: "${SERVER_PASSWORD}"
      CS2_MAXPLAYERS: "${MAX_PLAYERS}"
      CS2_RCONPW: "${ADMIN_PASSWORD}"
      SRCDS_TOKEN: "${SRCDS_TOKEN}"
      CS2_GAMEALIAS: competitive
      TZ: Europe/London
    ports:
      - "27015:27015/tcp"
      - "27015:27015/udp"
      - "27020:27020/udp"
    volumes:
      - ./cs2:/home/steam/cs2-dedicated
    mem_limit: 4g
    stop_grace_period: 30s
    restart: "no"
    labels:
      homelab.name: "Counter-Strike 2"
      homelab.backup: "skip"
"###,
        },
        Template {
            id: "modpack",
            name: "Minecraft modpack",
            category: "game",
            description: "Any modpack from Modrinth (Cobblemon, Fabulously Optimized, Better MC…), set up automatically.",
            memory_gb: 5.0,
            ports: vec![p(25568, "tcp")],
            inputs: vec![
                input("MODPACK", "Modrinth modpack", "text", "cobblemon-fabric", false, "The name at the end of its Modrinth link: modrinth.com/modpack/cobblemon-fabric → cobblemon-fabric."),
                input("MAX_PLAYERS", "Max players", "number", "10", false, "1 to 100."),
                input("MOTD", "Message of the day", "text", "Homelab modpack server", false, ""),
            ],
            connect: "Players install the same modpack (easiest with the Modrinth App or Prism Launcher), then Multiplayer → Add Server → 192.168.1.50:25568. The first start downloads the pack and can take several minutes.",
            compose: r###"name: modpack
services:
  modpack:
    image: itzg/minecraft-server:latest
    container_name: modpack
    environment:
      EULA: "TRUE"
      TYPE: MODRINTH
      MODRINTH_MODPACK: "${MODPACK}"
      MEMORY: 4G
      MAX_PLAYERS: "${MAX_PLAYERS}"
      MOTD: "${MOTD}"
      TZ: Europe/London
    ports:
      - "25568:25565"
    volumes:
      - ./data:/data
    mem_limit: 6g
    stop_grace_period: 2m
    tty: true
    stdin_open: true
    restart: "no"
    labels:
      homelab.name: "Minecraft modpack"
      homelab.backup: "/data/world /data/server.properties /data/ops.json /data/whitelist.json"
"###,
        },
        // ------------------------------------------------------------ apps
        Template {
            id: "adguard",
            name: "AdGuard Home",
            category: "app",
            description: "Blocks ads and trackers for every device on your network (phones and TVs too) by acting as their DNS server.",
            memory_gb: 0.2,
            ports: vec![p(53, "udp"), p(53, "tcp"), p(3000, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:3000 for the setup. On the Admin web interface step set the port to 3000, keep DNS on port 53, and create your login. Then set your router's DNS server (or a device's DNS) to 192.168.1.50.",
            compose: r###"name: adguard
services:
  adguard:
    image: adguard/adguardhome:latest
    container_name: adguard
    network_mode: host          # sees each device's real address in its stats
    volumes:
      - ./work:/opt/adguardhome/work
      - ./conf:/opt/adguardhome/conf
    restart: unless-stopped
    labels:
      homelab.name: "AdGuard Home"
      homelab.url: "http://192.168.1.50:3000"
      homelab.backup: "/opt/adguardhome/conf"
"###,
        },
        Template {
            id: "playit",
            name: "playit.gg tunnel",
            category: "app",
            description: "Lets friends without Tailscale join your game servers over the internet, without opening ports on your router. Free.",
            memory_gb: 0.05,
            ports: vec![],
            inputs: vec![input("SECRET_KEY", "playit secret key", "password", "", false, "Make a free account at playit.gg → Agents → Add agent → Docker, and copy the secret key it shows.")],
            connect: "Now open any game server → Overview → How to join → Make it public. The app creates the playit.gg tunnel and shows the address to give friends.",
            compose: r###"name: playit
services:
  playit:
    image: ghcr.io/playit-cloud/playit-agent:latest
    container_name: playit
    network_mode: host          # reaches the game ports on this server
    environment:
      SECRET_KEY: "${SECRET_KEY}"
    restart: unless-stopped
    labels:
      homelab.name: "playit.gg tunnel"
"###,
        },
        Template {
            id: "vaultwarden",
            name: "Vaultwarden",
            category: "app",
            description: "Your own password manager, compatible with all the Bitwarden apps and browser extensions.",
            memory_gb: 0.1,
            ports: vec![p(8222, "tcp")],
            inputs: vec![],
            connect: "Browsers and the Bitwarden apps need HTTPS. Easiest: in the Tailscale admin console turn on HTTPS (DNS → HTTPS certificates), then run once: ssh -t debian sudo tailscale serve --bg --https=8443 http://127.0.0.1:8222 and open https://<server>.<your-tailnet>.ts.net:8443. Create your account there, then turn sign-ups off (edit SIGNUPS_ALLOWED in /opt/homelab/vaultwarden/compose.yaml and restart).",
            compose: r###"name: vaultwarden
services:
  vaultwarden:
    image: vaultwarden/server:latest
    container_name: vaultwarden
    environment:
      SIGNUPS_ALLOWED: "true"
      TZ: Europe/London
    ports:
      - "8222:80"
    volumes:
      - ./data:/data
    restart: unless-stopped
    labels:
      homelab.name: "Vaultwarden"
      homelab.url: "http://192.168.1.50:8222"
      homelab.backup: "/data"
"###,
        },
        Template {
            id: "immich",
            name: "Immich",
            category: "app",
            description: "Google Photos replacement: automatic phone backup, face and object search, albums, sharing. Uses about 2–3 GB of memory.",
            memory_gb: 3.0,
            ports: vec![p(2283, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:2283 and create the admin account, then install the Immich phone app to back up your photos. Photos are stored in /opt/homelab/immich/library. Immich makes its own database backups, so nightly backups skip it; your photos are best copied with Syncthing or similar.",
            // Immich's official install files are downloaded instead (see post_install).
            compose: "",
        },
        Template {
            id: "jellyseerr",
            name: "Jellyseerr",
            category: "app",
            description: "A nice page where you (and family) can request films and series for Jellyfin.",
            memory_gb: 0.3,
            ports: vec![p(5055, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:5055, choose \"Use your Jellyfin account\", and enter http://192.168.1.50:8096 as the Jellyfin address.",
            compose: r###"name: jellyseerr
services:
  jellyseerr:
    image: fallenbagel/jellyseerr:latest
    container_name: jellyseerr
    environment:
      TZ: Europe/London
    ports:
      - "5055:5055"
    volumes:
      - ./config:/app/config
    restart: unless-stopped
    labels:
      homelab.name: "Jellyseerr"
      homelab.url: "http://192.168.1.50:5055"
"###,
        },
        Template {
            id: "qbittorrent",
            name: "qBittorrent",
            category: "app",
            description: "Torrent client with a web page. Finished downloads go to Movies/Shows folders that Jellyfin can pick up.",
            memory_gb: 0.4,
            ports: vec![p(8090, "tcp"), p(6881, "tcp"), p(6881, "udp")],
            inputs: vec![input("DOWNLOADS_DIR", "Downloads folder on the server", "path", "/home/you/Videos/downloads", false, "Created if it doesn't exist. Inside it: movies/, shows/ and a hidden .incomplete/ for unfinished downloads.")],
            connect: "Jellyfin now sees your downloads at /downloads (read-only). In Jellyfin → Dashboard → Libraries, add a Movies library for /downloads/movies and a Shows library for /downloads/shows. Then open http://192.168.1.50:8090: user admin, temporary password in qBittorrent's Logs tab. When adding a torrent, pick the Movies or Shows category.",
            compose: r###"name: qbittorrent
services:
  qbittorrent:
    image: lscr.io/linuxserver/qbittorrent:latest
    container_name: qbittorrent
    environment:
      PUID: "1000"
      PGID: "1000"
      TZ: Europe/London
      WEBUI_PORT: "8090"
    ports:
      - "8090:8090"
      - "6881:6881"
      - "6881:6881/udp"
    volumes:
      - ./config:/config
      - "${DOWNLOADS_DIR}:/downloads"
    restart: unless-stopped
    labels:
      homelab.name: "qBittorrent"
      homelab.url: "http://192.168.1.50:8090"
      homelab.backup: "/config"
"###,
        },
        Template {
            id: "freshrss",
            name: "FreshRSS",
            category: "app",
            description: "Follow news sites and blogs in one place (RSS reader), with phone app support.",
            memory_gb: 0.2,
            ports: vec![p(8085, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:8085 and follow the setup (choose SQLite as the database).",
            compose: r###"name: freshrss
services:
  freshrss:
    image: freshrss/freshrss:latest
    container_name: freshrss
    environment:
      TZ: Europe/London
      CRON_MIN: "*/20"
    ports:
      - "8085:80"
    volumes:
      - ./data:/var/www/FreshRSS/data
      - ./extensions:/var/www/FreshRSS/extensions
    restart: unless-stopped
    labels:
      homelab.name: "FreshRSS"
      homelab.url: "http://192.168.1.50:8085"
"###,
        },
        Template {
            id: "mealie",
            name: "Mealie",
            category: "app",
            description: "Recipe manager and meal planner. Import recipes from any website with one link.",
            memory_gb: 0.5,
            ports: vec![p(9925, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:9925 and log in with changeme@example.com / MyPassword, then change them straight away.",
            compose: r###"name: mealie
services:
  mealie:
    image: ghcr.io/mealie-recipes/mealie:latest
    container_name: mealie
    environment:
      ALLOW_SIGNUP: "false"
      BASE_URL: "http://192.168.1.50:9925"
      TZ: Europe/London
    ports:
      - "9925:9000"
    volumes:
      - ./data:/app/data
    restart: unless-stopped
    labels:
      homelab.name: "Mealie"
      homelab.url: "http://192.168.1.50:9925"
"###,
        },
        Template {
            id: "stirling-pdf",
            name: "Stirling-PDF",
            category: "app",
            description: "Merge, split, compress, convert and sign PDFs in your browser. Files never leave your server.",
            memory_gb: 0.8,
            ports: vec![p(8087, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:8087.",
            compose: r###"name: stirling-pdf
services:
  stirling-pdf:
    image: stirlingtools/stirling-pdf:latest
    container_name: stirling-pdf
    ports:
      - "8087:8080"
    volumes:
      - ./configs:/configs
    restart: unless-stopped
    labels:
      homelab.name: "Stirling-PDF"
      homelab.url: "http://192.168.1.50:8087"
"###,
        },
        Template {
            id: "it-tools",
            name: "IT-Tools",
            category: "app",
            description: "Dozens of handy little tools: converters, generators, QR codes, password makers and more.",
            memory_gb: 0.05,
            ports: vec![p(8086, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:8086.",
            compose: r###"name: it-tools
services:
  it-tools:
    image: corentinth/it-tools:latest
    container_name: it-tools
    ports:
      - "8086:80"
    restart: unless-stopped
    labels:
      homelab.name: "IT-Tools"
      homelab.url: "http://192.168.1.50:8086"
"###,
        },
        Template {
            id: "kavita",
            name: "Kavita",
            category: "app",
            description: "Read your ebooks, comics and manga in the browser, with progress sync.",
            memory_gb: 0.3,
            ports: vec![p(5000, "tcp")],
            inputs: vec![input("BOOKS_DIR", "Books folder on the server", "path", "/home/you/Books", false, "An existing folder on the Debian server.")],
            connect: "Open http://192.168.1.50:5000, create your admin account, then add a library pointing at /books.",
            compose: r###"name: kavita
services:
  kavita:
    image: jvmilazz0/kavita:latest
    container_name: kavita
    environment:
      TZ: Europe/London
    ports:
      - "5000:5000"
    volumes:
      - ./config:/kavita/config
      - "${BOOKS_DIR}:/books"
    restart: unless-stopped
    labels:
      homelab.name: "Kavita"
      homelab.url: "http://192.168.1.50:5000"
"###,
        },
        Template {
            id: "nextcloud",
            name: "Nextcloud",
            category: "app",
            description: "Your own Google Drive / Dropbox: files, photos, calendar and contacts, with desktop and phone apps.",
            memory_gb: 0.6,
            ports: vec![p(8088, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:8088, create your admin account, and keep SQLite (fine for a few users).",
            compose: r###"name: nextcloud
services:
  nextcloud:
    image: nextcloud:latest
    container_name: nextcloud
    environment:
      NEXTCLOUD_TRUSTED_DOMAINS: "192.168.1.50 100.100.10.20"
      SQLITE_DATABASE: nextcloud
    ports:
      - "8088:80"
    volumes:
      - ./html:/var/www/html
    restart: unless-stopped
    labels:
      homelab.name: "Nextcloud"
      homelab.url: "http://192.168.1.50:8088"
      homelab.backup: "/var/www/html/config /var/www/html/data"
"###,
        },
        Template {
            id: "uptime-kuma",
            name: "Uptime Kuma",
            category: "app",
            description: "Watches websites and services and tells you when one goes down. Nice status pages.",
            memory_gb: 0.3,
            ports: vec![p(3001, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:3001 and create your admin account.",
            compose: r###"name: uptime-kuma
services:
  uptime-kuma:
    image: louislam/uptime-kuma:1
    container_name: uptime-kuma
    ports:
      - "3001:3001"
    volumes:
      - ./data:/app/data
    restart: unless-stopped
    labels:
      homelab.name: "Uptime Kuma"
      homelab.url: "http://192.168.1.50:3001"
"###,
        },
        Template {
            id: "homepage",
            name: "Homepage",
            category: "app",
            description: "A start page for your homelab: every service as a tile with live stats, plus search, weather and bookmarks.",
            memory_gb: 0.2,
            ports: vec![p(3030, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:3030. Your tiles live in /opt/homelab/homepage/config: edit services.yaml to add your servers (name, href, icon), and widgets.yaml for the top bar. Changes show up when you reload the page. See gethomepage.dev for every widget.",
            compose: r###"name: homepage
services:
  homepage:
    image: ghcr.io/gethomepage/homepage:latest
    container_name: homepage
    environment:
      HOMEPAGE_ALLOWED_HOSTS: "192.168.1.50:3030,100.100.10.20:3030,localhost:3030"
    ports:
      - "3030:3000"
    volumes:
      - ./config:/app/config
    restart: unless-stopped
    labels:
      homelab.name: "Homepage"
      homelab.url: "http://192.168.1.50:3030"
      homelab.backup: "/app/config"
"###,
        },
        Template {
            id: "homeassistant",
            name: "Home Assistant",
            category: "app",
            description: "Smart-home hub: lights, sensors, automations. Finds devices on your network.",
            memory_gb: 0.8,
            ports: vec![p(8123, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:8123 and follow the setup.",
            compose: r###"name: homeassistant
services:
  homeassistant:
    image: ghcr.io/home-assistant/home-assistant:stable
    container_name: homeassistant
    network_mode: host
    environment:
      TZ: Europe/London
    volumes:
      - ./config:/config
    restart: unless-stopped
    labels:
      homelab.name: "Home Assistant"
      homelab.url: "http://192.168.1.50:8123"
"###,
        },
        Template {
            id: "navidrome",
            name: "Navidrome",
            category: "app",
            description: "Your own music streaming (like Spotify) from a folder of music files. Works with phone apps.",
            memory_gb: 0.3,
            ports: vec![p(4533, "tcp")],
            inputs: vec![input("MUSIC_DIR", "Music folder on the server", "path", "/home/you/Music", false, "An existing folder on the Debian server. It's only read, never changed.")],
            connect: "Open http://192.168.1.50:4533 and create your admin account.",
            compose: r###"name: navidrome
services:
  navidrome:
    image: deluan/navidrome:latest
    container_name: navidrome
    user: "1000:1000"
    ports:
      - "4533:4533"
    volumes:
      - ./data:/data
      - "${MUSIC_DIR}:/music:ro"
    restart: unless-stopped
    labels:
      homelab.name: "Navidrome"
      homelab.url: "http://192.168.1.50:4533"
      homelab.backup: "/data"
"###,
        },
        Template {
            id: "audiobookshelf",
            name: "Audiobookshelf",
            category: "app",
            description: "Audiobooks and podcasts, with progress sync and phone apps.",
            memory_gb: 0.4,
            ports: vec![p(13378, "tcp")],
            inputs: vec![input("BOOKS_DIR", "Audiobooks folder on the server", "path", "/home/you/Audiobooks", false, "An existing folder on the Debian server.")],
            connect: "Open http://192.168.1.50:13378 and create your admin account.",
            compose: r###"name: audiobookshelf
services:
  audiobookshelf:
    image: ghcr.io/advplyr/audiobookshelf:latest
    container_name: audiobookshelf
    ports:
      - "13378:80"
    volumes:
      - ./config:/config
      - ./metadata:/metadata
      - "${BOOKS_DIR}:/audiobooks"
    environment:
      TZ: Europe/London
    restart: unless-stopped
    labels:
      homelab.name: "Audiobookshelf"
      homelab.url: "http://192.168.1.50:13378"
      homelab.backup: "/config /metadata"
"###,
        },
        Template {
            id: "syncthing",
            name: "Syncthing",
            category: "app",
            description: "Keeps folders in sync between your PC, phone and the server. No cloud.",
            memory_gb: 0.3,
            ports: vec![p(8384, "tcp"), p(22000, "tcp"), p(22000, "udp"), p(21027, "udp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:8384 and set a GUI password first (Actions → Settings → GUI).",
            compose: r###"name: syncthing
services:
  syncthing:
    image: syncthing/syncthing:latest
    container_name: syncthing
    environment:
      PUID: "1000"
      PGID: "1000"
    ports:
      - "8384:8384"
      - "22000:22000/tcp"
      - "22000:22000/udp"
      - "21027:21027/udp"
    volumes:
      - ./data:/var/syncthing
    restart: unless-stopped
    labels:
      homelab.name: "Syncthing"
      homelab.url: "http://192.168.1.50:8384"
"###,
        },
        Template {
            id: "pihole",
            name: "Pi-hole",
            category: "app",
            description: "The classic network-wide ad blocker: point your router's DNS at it and every device gets fewer ads and trackers.",
            memory_gb: 0.2,
            ports: vec![p(53, "udp"), p(53, "tcp"), p(8053, "tcp")],
            inputs: vec![input("ADMIN_PASSWORD", "Admin password", "password", "", false, "For the Pi-hole web page.")],
            connect: "Open http://192.168.1.50:8053/admin and log in with your password. Then set your router's DNS server (or one device's DNS, to try it first) to 192.168.1.50. Only run one ad blocker: Pi-hole and AdGuard Home both need port 53.",
            compose: r###"name: pihole
services:
  pihole:
    image: pihole/pihole:latest
    container_name: pihole
    ports:
      - "53:53/tcp"
      - "53:53/udp"
      - "8053:80/tcp"
    environment:
      TZ: Europe/London
      FTLCONF_webserver_api_password: "${ADMIN_PASSWORD}"
      FTLCONF_dns_listeningMode: "all"
    volumes:
      - ./etc-pihole:/etc/pihole
    restart: unless-stopped
    labels:
      homelab.name: "Pi-hole"
      homelab.url: "http://192.168.1.50:8053/admin"
      homelab.backup: "/etc/pihole"
"###,
        },
        Template {
            id: "filebrowser",
            name: "File Browser",
            category: "app",
            description: "Browse, upload, download and share the server's files from a web page.",
            memory_gb: 0.1,
            ports: vec![p(8095, "tcp")],
            inputs: vec![input("FILES_DIR", "Folder to show", "path", "/home/you", false, "The folder on the server you want to browse.")],
            connect: "Open http://192.168.1.50:8095 and log in as admin. The first password is random: find it in File Browser's Logs tab (search for password), then change it under Settings.",
            compose: r###"name: filebrowser
services:
  filebrowser:
    image: filebrowser/filebrowser:s6
    container_name: filebrowser
    environment:
      PUID: "1000"
      PGID: "1000"
    ports:
      - "8095:80"
    volumes:
      - "${FILES_DIR}:/srv"
      - ./database:/database
      - ./config:/config
    restart: unless-stopped
    labels:
      homelab.name: "File Browser"
      homelab.url: "http://192.168.1.50:8095"
      homelab.backup: "/database /config"
"###,
        },
        Template {
            id: "gitea",
            name: "Gitea",
            category: "app",
            description: "Your own GitHub: git repositories, issues and pull requests on your server.",
            memory_gb: 0.3,
            ports: vec![p(3010, "tcp"), p(2222, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:3010. On the setup page keep SQLite, set the Server Domain to 192.168.1.50, the SSH port to 2222 and the base URL to http://192.168.1.50:3010/, and create the admin account at the bottom.",
            compose: r###"name: gitea
services:
  gitea:
    image: gitea/gitea:latest
    container_name: gitea
    environment:
      USER_UID: "1000"
      USER_GID: "1000"
    ports:
      - "3010:3000"
      - "2222:22"
    volumes:
      - ./data:/data
    restart: unless-stopped
    labels:
      homelab.name: "Gitea"
      homelab.url: "http://192.168.1.50:3010"
      homelab.backup: "/data"
"###,
        },
        Template {
            id: "actual",
            name: "Actual Budget",
            category: "app",
            description: "Simple, private budgeting: envelopes, bank imports, reports, on your phone and PC.",
            memory_gb: 0.2,
            ports: vec![p(5006, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:5006 and set a server password. Browsers only allow Actual on https or the same PC, so for phones use Tailscale's HTTPS (tailscale serve) or open it on the server itself.",
            compose: r###"name: actual
services:
  actual:
    image: actualbudget/actual-server:latest
    container_name: actual
    ports:
      - "5006:5006"
    volumes:
      - ./data:/data
    restart: unless-stopped
    labels:
      homelab.name: "Actual Budget"
      homelab.url: "http://192.168.1.50:5006"
      homelab.backup: "/data"
"###,
        },
        Template {
            id: "linkding",
            name: "linkding",
            category: "app",
            description: "A fast, tidy bookmark manager with tags, search and a browser extension.",
            memory_gb: 0.1,
            ports: vec![p(9090, "tcp")],
            inputs: vec![input("ADMIN_PASSWORD", "Admin password", "password", "", false, "For the user admin.")],
            connect: "Open http://192.168.1.50:9090 and log in as admin with your password. Add the linkding browser extension to save pages in one click.",
            compose: r###"name: linkding
services:
  linkding:
    image: sissbruecker/linkding:latest
    container_name: linkding
    environment:
      LD_SUPERUSER_NAME: admin
      LD_SUPERUSER_PASSWORD: "${ADMIN_PASSWORD}"
    ports:
      - "9090:9090"
    volumes:
      - ./data:/etc/linkding/data
    restart: unless-stopped
    labels:
      homelab.name: "linkding"
      homelab.url: "http://192.168.1.50:9090"
      homelab.backup: "/etc/linkding/data"
"###,
        },
        Template {
            id: "memos",
            name: "Memos",
            category: "app",
            description: "Quick notes and a private timeline of thoughts, with tags and markdown.",
            memory_gb: 0.1,
            ports: vec![p(5230, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:5230. The first account you create is the admin.",
            compose: r###"name: memos
services:
  memos:
    image: neosmemo/memos:stable
    container_name: memos
    ports:
      - "5230:5230"
    volumes:
      - ./data:/var/opt/memos
    restart: unless-stopped
    labels:
      homelab.name: "Memos"
      homelab.url: "http://192.168.1.50:5230"
      homelab.backup: "/var/opt/memos"
"###,
        },
        Template {
            id: "ntfy",
            name: "ntfy",
            category: "app",
            description: "Your own push notifications to your phone, from scripts, apps and this homelab.",
            memory_gb: 0.1,
            ports: vec![p(8093, "tcp")],
            inputs: vec![],
            connect: "In the ntfy phone app, add http://192.168.1.50:8093 as a server (Settings → Default server), then subscribe to a topic. Away from home it works over Tailscale.",
            compose: r###"name: ntfy
services:
  ntfy:
    image: binwiederhier/ntfy:latest
    container_name: ntfy
    command: serve
    environment:
      NTFY_BASE_URL: "http://192.168.1.50:8093"
      NTFY_CACHE_FILE: /var/cache/ntfy/cache.db
      NTFY_ATTACHMENT_CACHE_DIR: /var/cache/ntfy/attachments
      TZ: Europe/London
    ports:
      - "8093:80"
    volumes:
      - ./cache:/var/cache/ntfy
      - ./etc:/etc/ntfy
    restart: unless-stopped
    labels:
      homelab.name: "ntfy"
      homelab.url: "http://192.168.1.50:8093"
      homelab.backup: "/etc/ntfy"
"###,
        },
        Template {
            id: "excalidraw",
            name: "Excalidraw",
            category: "app",
            description: "A hand-drawn style whiteboard for sketches and diagrams, right in the browser.",
            memory_gb: 0.05,
            ports: vec![p(8094, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:8094. Drawings are saved in your browser; use Save to file to keep them.",
            compose: r###"name: excalidraw
services:
  excalidraw:
    image: excalidraw/excalidraw:latest
    container_name: excalidraw
    ports:
      - "8094:80"
    restart: unless-stopped
    labels:
      homelab.name: "Excalidraw"
      homelab.url: "http://192.168.1.50:8094"
      homelab.backup: "skip"
"###,
        },
        Template {
            id: "homebox",
            name: "Homebox",
            category: "app",
            description: "Keep track of everything you own: where it is, receipts, warranties, with QR labels.",
            memory_gb: 0.1,
            ports: vec![p(7745, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:7745 and register your account. Once everyone has one, you can turn registration off in /opt/homelab/homebox/compose.yaml.",
            compose: r###"name: homebox
services:
  homebox:
    image: ghcr.io/sysadminsmedia/homebox:latest
    container_name: homebox
    environment:
      HBOX_LOG_LEVEL: info
      HBOX_OPTIONS_ALLOW_REGISTRATION: "true"
      TZ: Europe/London
    ports:
      - "7745:7745"
    volumes:
      - ./data:/data
    restart: unless-stopped
    labels:
      homelab.name: "Homebox"
      homelab.url: "http://192.168.1.50:7745"
      homelab.backup: "/data"
"###,
        },
        Template {
            id: "code-server",
            name: "VS Code (code-server)",
            category: "app",
            description: "Visual Studio Code in your browser, running on the server: code from any device.",
            memory_gb: 0.5,
            ports: vec![p(8443, "tcp")],
            inputs: vec![input("ADMIN_PASSWORD", "Admin password", "password", "", false, "To open the editor.")],
            connect: "Open http://192.168.1.50:8443 and enter your password. Your files are in /opt/homelab/code-server/config/workspace.",
            compose: r###"name: code-server
services:
  code-server:
    image: lscr.io/linuxserver/code-server:latest
    container_name: code-server
    environment:
      PUID: "1000"
      PGID: "1000"
      TZ: Europe/London
      PASSWORD: "${ADMIN_PASSWORD}"
      DEFAULT_WORKSPACE: /config/workspace
    ports:
      - "8443:8443"
    volumes:
      - ./config:/config
    restart: unless-stopped
    labels:
      homelab.name: "VS Code"
      homelab.url: "http://192.168.1.50:8443"
      homelab.backup: "/config"
"###,
        },
        Template {
            id: "openspeedtest",
            name: "OpenSpeedTest",
            category: "app",
            description: "Test the speed between any device and your server: handy for Wi-Fi black spots.",
            memory_gb: 0.05,
            ports: vec![p(3005, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:3005 on a phone or PC and press Start.",
            compose: r###"name: openspeedtest
services:
  openspeedtest:
    image: openspeedtest/latest:latest
    container_name: openspeedtest
    ports:
      - "3005:3000"
    restart: unless-stopped
    labels:
      homelab.name: "OpenSpeedTest"
      homelab.url: "http://192.168.1.50:3005"
      homelab.backup: "skip"
"###,
        },
        Template {
            id: "changedetection",
            name: "changedetection.io",
            category: "app",
            description: "Watches web pages and tells you when they change: prices, stock, news, job posts.",
            memory_gb: 0.2,
            ports: vec![p(5005, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:5005 and add a page to watch. Under Settings → Notifications you can send alerts to ntfy or Discord.",
            compose: r###"name: changedetection
services:
  changedetection:
    image: ghcr.io/dgtlmoon/changedetection.io:latest
    container_name: changedetection
    environment:
      BASE_URL: "http://192.168.1.50:5005"
    ports:
      - "5005:5000"
    volumes:
      - ./datastore:/datastore
    restart: unless-stopped
    labels:
      homelab.name: "changedetection.io"
      homelab.url: "http://192.168.1.50:5005"
      homelab.backup: "/datastore"
"###,
        },
        Template {
            id: "dokuwiki",
            name: "DokuWiki",
            category: "app",
            description: "A simple wiki for notes, guides and how-tos. No database needed.",
            memory_gb: 0.1,
            ports: vec![p(8097, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:8097/install.php once to name the wiki and create the admin account.",
            compose: r###"name: dokuwiki
services:
  dokuwiki:
    image: lscr.io/linuxserver/dokuwiki:latest
    container_name: dokuwiki
    environment:
      PUID: "1000"
      PGID: "1000"
      TZ: Europe/London
    ports:
      - "8097:80"
    volumes:
      - ./config:/config
    restart: unless-stopped
    labels:
      homelab.name: "DokuWiki"
      homelab.url: "http://192.168.1.50:8097"
      homelab.backup: "/config"
"###,
        },
        Template {
            id: "grocy",
            name: "Grocy",
            category: "app",
            description: "Groceries and household: what's in the fridge, shopping lists, chores and recipes.",
            memory_gb: 0.1,
            ports: vec![p(9283, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:9283 and log in as admin with password admin, then change it straight away (top right → Change password).",
            compose: r###"name: grocy
services:
  grocy:
    image: lscr.io/linuxserver/grocy:latest
    container_name: grocy
    environment:
      PUID: "1000"
      PGID: "1000"
      TZ: Europe/London
    ports:
      - "9283:80"
    volumes:
      - ./config:/config
    restart: unless-stopped
    labels:
      homelab.name: "Grocy"
      homelab.url: "http://192.168.1.50:9283"
      homelab.backup: "/config"
"###,
        },
        Template {
            id: "paperless",
            name: "Paperless-ngx",
            category: "app",
            description: "Scan your paper post and bills: it reads the text, tags them and makes everything searchable. Uses about 1 GB.",
            memory_gb: 1.0,
            ports: vec![p(8010, "tcp")],
            inputs: vec![input("ADMIN_PASSWORD", "Admin password", "password", "", false, "For the user admin.")],
            connect: "Open http://192.168.1.50:8010 and log in as admin with your password. Drop scans or PDFs into /opt/homelab/paperless/consume (or upload them on the page) and they're read automatically.",
            compose: r###"name: paperless
services:
  broker:
    image: docker.io/library/redis:7
    container_name: paperless-redis
    volumes:
      - ./redis:/data
    restart: unless-stopped
    labels:
      homelab.backup: "skip"
  paperless:
    image: ghcr.io/paperless-ngx/paperless-ngx:latest
    container_name: paperless
    depends_on:
      - broker
    environment:
      PAPERLESS_REDIS: redis://broker:6379
      PAPERLESS_URL: "http://192.168.1.50:8010"
      PAPERLESS_ADMIN_USER: admin
      PAPERLESS_ADMIN_PASSWORD: "${ADMIN_PASSWORD}"
      PAPERLESS_TIME_ZONE: Europe/London
      PAPERLESS_OCR_LANGUAGE: eng
      USERMAP_UID: "1000"
      USERMAP_GID: "1000"
    ports:
      - "8010:8000"
    volumes:
      - ./data:/usr/src/paperless/data
      - ./media:/usr/src/paperless/media
      - ./export:/usr/src/paperless/export
      - ./consume:/usr/src/paperless/consume
    restart: unless-stopped
    labels:
      homelab.name: "Paperless-ngx"
      homelab.url: "http://192.168.1.50:8010"
      homelab.backup: "/usr/src/paperless/data /usr/src/paperless/media"
"###,
        },
        // ------------------------------------------------------------ more apps (0.8.4)
        Template {
            id: "sonarr",
            name: "Sonarr",
            category: "app",
            description: "Finds and downloads new episodes of your series automatically (with Prowlarr and qBittorrent), then files them for Jellyfin.",
            memory_gb: 0.3,
            ports: vec![p(8989, "tcp")],
            inputs: vec![input("DOWNLOADS_DIR", "Downloads folder on the server", "path", "/home/you/Videos/downloads", false, "Use the same folder as qBittorrent, so Sonarr sees finished downloads. Shows go in its shows/ folder.")],
            connect: "Open http://192.168.1.50:8989. Settings → Media Management → add /downloads/shows as the root folder. Settings → Download Clients → qBittorrent at 192.168.1.50 port 8090, category Shows. Add indexers through Prowlarr.",
            compose: r###"name: sonarr
services:
  sonarr:
    image: lscr.io/linuxserver/sonarr:latest
    container_name: sonarr
    environment:
      PUID: "1000"
      PGID: "1000"
      TZ: Europe/London
    ports:
      - "8989:8989"
    volumes:
      - ./config:/config
      - "${DOWNLOADS_DIR}:/downloads"
    mem_limit: 1g
    restart: unless-stopped
    labels:
      homelab.name: "Sonarr"
      homelab.url: "http://192.168.1.50:8989"
      homelab.backup: "/config"
"###,
        },
        Template {
            id: "radarr",
            name: "Radarr",
            category: "app",
            description: "Like Sonarr, for films: finds, downloads and files them for Jellyfin automatically.",
            memory_gb: 0.3,
            ports: vec![p(7878, "tcp")],
            inputs: vec![input("DOWNLOADS_DIR", "Downloads folder on the server", "path", "/home/you/Videos/downloads", false, "Use the same folder as qBittorrent. Films go in its movies/ folder.")],
            connect: "Open http://192.168.1.50:7878. Settings → Media Management → add /downloads/movies as the root folder. Settings → Download Clients → qBittorrent at 192.168.1.50 port 8090, category Movies.",
            compose: r###"name: radarr
services:
  radarr:
    image: lscr.io/linuxserver/radarr:latest
    container_name: radarr
    environment:
      PUID: "1000"
      PGID: "1000"
      TZ: Europe/London
    ports:
      - "7878:7878"
    volumes:
      - ./config:/config
      - "${DOWNLOADS_DIR}:/downloads"
    mem_limit: 1g
    restart: unless-stopped
    labels:
      homelab.name: "Radarr"
      homelab.url: "http://192.168.1.50:7878"
      homelab.backup: "/config"
"###,
        },
        Template {
            id: "lidarr",
            name: "Lidarr",
            category: "app",
            description: "Like Sonarr, for music albums. Works well with Navidrome.",
            memory_gb: 0.3,
            ports: vec![p(8686, "tcp")],
            inputs: vec![input("DOWNLOADS_DIR", "Downloads folder on the server", "path", "/home/you/Videos/downloads", false, "Use the same folder as qBittorrent.")],
            connect: "Open http://192.168.1.50:8686. Add /downloads/music as the root folder and qBittorrent (192.168.1.50:8090) as the download client.",
            compose: r###"name: lidarr
services:
  lidarr:
    image: lscr.io/linuxserver/lidarr:latest
    container_name: lidarr
    environment:
      PUID: "1000"
      PGID: "1000"
      TZ: Europe/London
    ports:
      - "8686:8686"
    volumes:
      - ./config:/config
      - "${DOWNLOADS_DIR}:/downloads"
    mem_limit: 1g
    restart: unless-stopped
    labels:
      homelab.name: "Lidarr"
      homelab.url: "http://192.168.1.50:8686"
      homelab.backup: "/config"
"###,
        },
        Template {
            id: "prowlarr",
            name: "Prowlarr",
            category: "app",
            description: "One place to manage torrent and Usenet search sites (indexers) for Sonarr, Radarr and Lidarr.",
            memory_gb: 0.2,
            ports: vec![p(9696, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:9696, add your indexers, then Settings → Apps → add Sonarr/Radarr/Lidarr (with their API keys from their Settings → General).",
            compose: r###"name: prowlarr
services:
  prowlarr:
    image: lscr.io/linuxserver/prowlarr:latest
    container_name: prowlarr
    environment:
      PUID: "1000"
      PGID: "1000"
      TZ: Europe/London
    ports:
      - "9696:9696"
    volumes:
      - ./config:/config
    mem_limit: 512m
    restart: unless-stopped
    labels:
      homelab.name: "Prowlarr"
      homelab.url: "http://192.168.1.50:9696"
      homelab.backup: "/config"
"###,
        },
        Template {
            id: "bazarr",
            name: "Bazarr",
            category: "app",
            description: "Downloads subtitles for everything Sonarr and Radarr get.",
            memory_gb: 0.2,
            ports: vec![p(6767, "tcp")],
            inputs: vec![input("DOWNLOADS_DIR", "Downloads folder on the server", "path", "/home/you/Videos/downloads", false, "The same folder as Sonarr and Radarr.")],
            connect: "Open http://192.168.1.50:6767 and connect Sonarr (port 8989) and Radarr (port 7878) under Settings, then pick subtitle languages and providers.",
            compose: r###"name: bazarr
services:
  bazarr:
    image: lscr.io/linuxserver/bazarr:latest
    container_name: bazarr
    environment:
      PUID: "1000"
      PGID: "1000"
      TZ: Europe/London
    ports:
      - "6767:6767"
    volumes:
      - ./config:/config
      - "${DOWNLOADS_DIR}:/downloads"
    mem_limit: 512m
    restart: unless-stopped
    labels:
      homelab.name: "Bazarr"
      homelab.url: "http://192.168.1.50:6767"
      homelab.backup: "/config"
"###,
        },
        Template {
            id: "plex",
            name: "Plex",
            category: "app",
            description: "Popular media server (an alternative to Jellyfin). Some features need a Plex Pass.",
            memory_gb: 1.0,
            ports: vec![p(32400, "tcp")],
            inputs: vec![
                input("MEDIA_DIR", "Media folder on the server", "path", "/home/you/Videos", false, "Must already exist. Plex sees it as /media."),
                input("PLEX_CLAIM", "Claim code (optional)", "text", "", true, "From plex.tv/claim (valid for 4 minutes). Links the server to your Plex account straight away."),
            ],
            connect: "Open http://192.168.1.50:32400/web, sign in, and add libraries from /media.",
            compose: r###"name: plex
services:
  plex:
    image: lscr.io/linuxserver/plex:latest
    container_name: plex
    network_mode: host
    environment:
      PUID: "1000"
      PGID: "1000"
      TZ: Europe/London
      VERSION: docker
      PLEX_CLAIM: "${PLEX_CLAIM}"
    volumes:
      - ./config:/config
      - "${MEDIA_DIR}:/media"
    mem_limit: 4g
    restart: unless-stopped
    labels:
      homelab.name: "Plex"
      homelab.url: "http://192.168.1.50:32400/web"
      homelab.backup: "skip"
"###,
        },
        Template {
            id: "calibre-web",
            name: "Calibre-Web",
            category: "app",
            description: "Read and download your e-books from any browser or e-reader (uses a Calibre library).",
            memory_gb: 0.2,
            ports: vec![p(8083, "tcp")],
            inputs: vec![input("BOOKS_DIR", "Calibre library folder on the server", "path", "/home/you/Books", false, "Must already exist and contain metadata.db (a Calibre library).")],
            connect: "Open http://192.168.1.50:8083 (user admin, password admin123: change it straight away) and set the library folder to /books.",
            compose: r###"name: calibre-web
services:
  calibre-web:
    image: lscr.io/linuxserver/calibre-web:latest
    container_name: calibre-web
    environment:
      PUID: "1000"
      PGID: "1000"
      TZ: Europe/London
    ports:
      - "8083:8083"
    volumes:
      - ./config:/config
      - "${BOOKS_DIR}:/books"
    mem_limit: 512m
    restart: unless-stopped
    labels:
      homelab.name: "Calibre-Web"
      homelab.url: "http://192.168.1.50:8083"
      homelab.backup: "/config"
"###,
        },
        Template {
            id: "portainer",
            name: "Portainer",
            category: "app",
            description: "A full Docker control panel in your browser, for when you want to see every container, image and network.",
            memory_gb: 0.1,
            ports: vec![p(9443, "tcp")],
            inputs: vec![],
            connect: "Open https://192.168.1.50:9443 within 5 minutes and create the admin account (your browser warns about the certificate the first time; that's expected).",
            compose: r###"name: portainer
services:
  portainer:
    image: portainer/portainer-ce:lts
    container_name: portainer
    ports:
      - "9443:9443"
    volumes:
      - /var/run/docker.sock:/var/run/docker.sock
      - ./data:/data
    mem_limit: 512m
    restart: unless-stopped
    labels:
      homelab.name: "Portainer"
      homelab.url: "https://192.168.1.50:9443"
      homelab.backup: "/data"
"###,
        },
        Template {
            id: "dozzle",
            name: "Dozzle",
            category: "app",
            description: "Live logs of every container on one page, with search. Read-only and very light.",
            memory_gb: 0.05,
            ports: vec![p(8081, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:8081.",
            compose: r###"name: dozzle
services:
  dozzle:
    image: amir20/dozzle:latest
    container_name: dozzle
    ports:
      - "8081:8080"
    volumes:
      - /var/run/docker.sock:/var/run/docker.sock:ro
    mem_limit: 256m
    restart: unless-stopped
    labels:
      homelab.name: "Dozzle"
      homelab.url: "http://192.168.1.50:8081"
"###,
        },
        Template {
            id: "glances",
            name: "Glances",
            category: "app",
            description: "Live CPU, memory, disk, network and temperature of the whole server on one page.",
            memory_gb: 0.1,
            ports: vec![p(61208, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:61208.",
            compose: r###"name: glances
services:
  glances:
    image: nicolargo/glances:latest-full
    container_name: glances
    pid: host
    environment:
      GLANCES_OPT: "-w"
      TZ: Europe/London
    ports:
      - "61208:61208"
    volumes:
      - /var/run/docker.sock:/var/run/docker.sock:ro
      - /etc/os-release:/etc/os-release:ro
    mem_limit: 512m
    restart: unless-stopped
    labels:
      homelab.name: "Glances"
      homelab.url: "http://192.168.1.50:61208"
"###,
        },
        Template {
            id: "netdata",
            name: "Netdata",
            category: "app",
            description: "Detailed live charts of everything on the server (per-second), with alerts. Uses a bit more memory than Glances.",
            memory_gb: 0.4,
            ports: vec![p(19999, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:19999. You can skip the sign-in it offers.",
            compose: r###"name: netdata
services:
  netdata:
    image: netdata/netdata:stable
    container_name: netdata
    pid: host
    cap_add:
      - SYS_PTRACE
      - SYS_ADMIN
    security_opt:
      - apparmor:unconfined
    ports:
      - "19999:19999"
    volumes:
      - ./config:/etc/netdata
      - ./lib:/var/lib/netdata
      - ./cache:/var/cache/netdata
      - /etc/passwd:/host/etc/passwd:ro
      - /etc/group:/host/etc/group:ro
      - /etc/os-release:/host/etc/os-release:ro
      - /proc:/host/proc:ro
      - /sys:/host/sys:ro
      - /var/run/docker.sock:/var/run/docker.sock:ro
    mem_limit: 1g
    restart: unless-stopped
    labels:
      homelab.name: "Netdata"
      homelab.url: "http://192.168.1.50:19999"
      homelab.backup: "/etc/netdata"
"###,
        },
        Template {
            id: "wg-easy",
            name: "WireGuard (wg-easy)",
            category: "app",
            description: "Your own VPN: reach your homelab (and browse safely) from anywhere. Make a QR code per phone or laptop.",
            memory_gb: 0.1,
            ports: vec![p(51820, "udp"), p(51821, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:51821 and create the admin account. Set the host to your public address (and forward UDP port 51820 on your router), then add a client and scan its QR code in the WireGuard app.",
            compose: r###"name: wg-easy
services:
  wg-easy:
    image: ghcr.io/wg-easy/wg-easy:15
    container_name: wg-easy
    environment:
      INSECURE: "true"
    ports:
      - "51820:51820/udp"
      - "51821:51821/tcp"
    volumes:
      - ./data:/etc/wireguard
      - /lib/modules:/lib/modules:ro
    cap_add:
      - NET_ADMIN
      - SYS_MODULE
    sysctls:
      - net.ipv4.ip_forward=1
      - net.ipv4.conf.all.src_valid_mark=1
    mem_limit: 256m
    restart: unless-stopped
    labels:
      homelab.name: "WireGuard"
      homelab.url: "http://192.168.1.50:51821"
      homelab.backup: "/etc/wireguard"
"###,
        },
        Template {
            id: "npm",
            name: "Nginx Proxy Manager",
            category: "app",
            description: "Give your servers nice addresses like jellyfin.yourdomain.com with free HTTPS certificates. Uses ports 80 and 443.",
            memory_gb: 0.2,
            ports: vec![p(80, "tcp"), p(443, "tcp"), p(81, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:81 and create the admin account. Point your domain at your home IP, forward ports 80 and 443 to this server, then add a proxy host per server.",
            compose: r###"name: npm
services:
  npm:
    image: jc21/nginx-proxy-manager:latest
    container_name: npm
    environment:
      TZ: Europe/London
    ports:
      - "80:80"
      - "443:443"
      - "81:81"
    volumes:
      - ./data:/data
      - ./letsencrypt:/etc/letsencrypt
    mem_limit: 512m
    restart: unless-stopped
    labels:
      homelab.name: "Nginx Proxy Manager"
      homelab.url: "http://192.168.1.50:81"
      homelab.backup: "/data /etc/letsencrypt"
"###,
        },
        Template {
            id: "duplicati",
            name: "Duplicati",
            category: "app",
            description: "Encrypted backups of your folders to the cloud (Google Drive, OneDrive, Backblaze, another server…) on a schedule.",
            memory_gb: 0.3,
            ports: vec![p(8200, "tcp")],
            inputs: vec![
                input("ENCRYPTION_KEY", "Settings encryption key", "password", "", false, "Protects Duplicati's saved settings. Keep it somewhere safe."),
                input("WEB_PASSWORD", "Web page password", "password", "", false, "To log in to Duplicati's page."),
            ],
            connect: "Open http://192.168.1.50:8200 and log in. Your homelab folders are at /source/opt/homelab and your home folder at /source/home.",
            compose: r###"name: duplicati
services:
  duplicati:
    image: lscr.io/linuxserver/duplicati:latest
    container_name: duplicati
    environment:
      PUID: "1000"
      PGID: "1000"
      TZ: Europe/London
      SETTINGS_ENCRYPTION_KEY: "${ENCRYPTION_KEY}"
      DUPLICATI__WEBSERVICE_PASSWORD: "${WEB_PASSWORD}"
    ports:
      - "8200:8200"
    volumes:
      - ./config:/config
      - /opt/homelab:/source/opt/homelab:ro
      - /home:/source/home:ro
    mem_limit: 1g
    restart: unless-stopped
    labels:
      homelab.name: "Duplicati"
      homelab.url: "http://192.168.1.50:8200"
      homelab.backup: "/config"
"###,
        },
        Template {
            id: "heimdall",
            name: "Heimdall",
            category: "app",
            description: "A simple start page with a tile for each of your apps.",
            memory_gb: 0.1,
            ports: vec![p(8091, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:8091 and add an application tile for each server.",
            compose: r###"name: heimdall
services:
  heimdall:
    image: lscr.io/linuxserver/heimdall:latest
    container_name: heimdall
    environment:
      PUID: "1000"
      PGID: "1000"
      TZ: Europe/London
    ports:
      - "8091:80"
    volumes:
      - ./config:/config
    mem_limit: 256m
    restart: unless-stopped
    labels:
      homelab.name: "Heimdall"
      homelab.url: "http://192.168.1.50:8091"
      homelab.backup: "/config"
"###,
        },
        Template {
            id: "dashy",
            name: "Dashy",
            category: "app",
            description: "A good-looking, very customisable dashboard for your homelab, with status checks.",
            memory_gb: 0.3,
            ports: vec![p(4000, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:4000 and use the edit button to add your servers.",
            compose: r###"name: dashy
services:
  dashy:
    image: lissy93/dashy:latest
    container_name: dashy
    environment:
      NODE_ENV: production
    ports:
      - "4000:8080"
    volumes:
      - ./user-data:/app/user-data
    mem_limit: 512m
    restart: unless-stopped
    labels:
      homelab.name: "Dashy"
      homelab.url: "http://192.168.1.50:4000"
      homelab.backup: "/app/user-data"
"###,
        },
        Template {
            id: "searxng",
            name: "SearXNG",
            category: "app",
            description: "Your own private search engine: searches Google, Bing and others for you, without tracking.",
            memory_gb: 0.2,
            ports: vec![p(8089, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:8089. To make it your browser's search engine, right-click the address bar on that page (Chrome) or use the + in the search box (Firefox).",
            compose: r###"name: searxng
services:
  searxng:
    image: searxng/searxng:latest
    container_name: searxng
    environment:
      SEARXNG_BASE_URL: "http://192.168.1.50:8089/"
    ports:
      - "8089:8080"
    volumes:
      - ./config:/etc/searxng
    mem_limit: 512m
    restart: unless-stopped
    labels:
      homelab.name: "SearXNG"
      homelab.url: "http://192.168.1.50:8089"
      homelab.backup: "/etc/searxng"
"###,
        },
        Template {
            id: "wallos",
            name: "Wallos",
            category: "app",
            description: "Keeps track of your subscriptions (Netflix, Spotify…) and what they cost each month, with reminders.",
            memory_gb: 0.1,
            ports: vec![p(8282, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:8282 and create your account.",
            compose: r###"name: wallos
services:
  wallos:
    image: bellamy/wallos:latest
    container_name: wallos
    environment:
      TZ: Europe/London
    ports:
      - "8282:80"
    volumes:
      - ./db:/var/www/html/db
      - ./logos:/var/www/html/images/uploads/logos
    mem_limit: 256m
    restart: unless-stopped
    labels:
      homelab.name: "Wallos"
      homelab.url: "http://192.168.1.50:8282"
      homelab.backup: "/var/www/html/db /var/www/html/images/uploads/logos"
"###,
        },
        Template {
            id: "ollama",
            name: "Ollama + Open WebUI",
            category: "app",
            description: "Your own ChatGPT-style AI that runs on the server, private. Slow without a good graphics card; small models (1–3B) work on a CPU.",
            memory_gb: 4.0,
            ports: vec![p(3002, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:3002 and create the admin account. Then Settings → Models → download a small model such as llama3.2:1b or qwen2.5:1.5b to start.",
            compose: r###"name: ollama
services:
  ollama:
    image: ollama/ollama:latest
    container_name: ollama
    volumes:
      - ./ollama:/root/.ollama
    mem_limit: 6g
    restart: unless-stopped
    labels:
      homelab.backup: "skip"
  open-webui:
    image: ghcr.io/open-webui/open-webui:main
    container_name: open-webui
    depends_on:
      - ollama
    environment:
      OLLAMA_BASE_URL: "http://ollama:11434"
    ports:
      - "3002:8080"
    volumes:
      - ./webui:/app/backend/data
    mem_limit: 2g
    restart: unless-stopped
    labels:
      homelab.name: "Open WebUI (AI chat)"
      homelab.url: "http://192.168.1.50:3002"
      homelab.backup: "/app/backend/data"
"###,
        },
        Template {
            id: "node-red",
            name: "Node-RED",
            category: "app",
            description: "Connect things together with drag-and-drop flows: smart home, alerts, little automations.",
            memory_gb: 0.2,
            ports: vec![p(1880, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:1880 and start dragging nodes in.",
            compose: r###"name: node-red
services:
  node-red:
    image: nodered/node-red:latest
    container_name: node-red
    user: "1000:1000"
    environment:
      TZ: Europe/London
    ports:
      - "1880:1880"
    volumes:
      - ./data:/data
    mem_limit: 512m
    restart: unless-stopped
    labels:
      homelab.name: "Node-RED"
      homelab.url: "http://192.168.1.50:1880"
      homelab.backup: "/data"
"###,
        },
        Template {
            id: "gotify",
            name: "Gotify",
            category: "app",
            description: "Send yourself push notifications from scripts and apps, with an Android app.",
            memory_gb: 0.05,
            ports: vec![p(8098, "tcp")],
            inputs: vec![input("ADMIN_PASSWORD", "Admin password", "password", "", false, "For the user admin.")],
            connect: "Open http://192.168.1.50:8098 and log in as admin.",
            compose: r###"name: gotify
services:
  gotify:
    image: gotify/server:latest
    container_name: gotify
    environment:
      GOTIFY_DEFAULTUSER_PASS: "${ADMIN_PASSWORD}"
      TZ: Europe/London
    ports:
      - "8098:80"
    volumes:
      - ./data:/app/data
    mem_limit: 256m
    restart: unless-stopped
    labels:
      homelab.name: "Gotify"
      homelab.url: "http://192.168.1.50:8098"
      homelab.backup: "/app/data"
"###,
        },
        Template {
            id: "vikunja",
            name: "Vikunja",
            category: "app",
            description: "To-do lists and projects (like Todoist or Trello), shared with family if you want.",
            memory_gb: 0.1,
            ports: vec![p(3456, "tcp")],
            inputs: vec![],
            connect: "Open http://192.168.1.50:3456 and register the first account.",
            compose: r###"name: vikunja
services:
  vikunja:
    image: vikunja/vikunja:latest
    container_name: vikunja
    user: "1000:1000"
    environment:
      VIKUNJA_SERVICE_PUBLICURL: "http://192.168.1.50:3456/"
      VIKUNJA_DATABASE_PATH: /db/vikunja.db
      VIKUNJA_SERVICE_TIMEZONE: Europe/London
    ports:
      - "3456:3456"
    volumes:
      - ./files:/app/vikunja/files
      - ./db:/db
    mem_limit: 256m
    restart: unless-stopped
    labels:
      homelab.name: "Vikunja"
      homelab.url: "http://192.168.1.50:3456"
      homelab.backup: "/app/vikunja/files /db"
"###,
        },
        // ------------------------------------------------------------ voice and more games (0.8.4)
        Template {
            id: "mumble",
            name: "Mumble",
            category: "game",
            description: "Low-latency voice chat for gaming, like a private TeamSpeak. Very light.",
            memory_gb: 0.1,
            ports: vec![p(64738, "tcp"), p(64738, "udp")],
            inputs: vec![input("SERVER_PASSWORD", "Server password", "password", "", true, "Leave empty for no password.")],
            connect: "In the Mumble app: Add New → address 192.168.1.50, port 64738. The SuperUser password is in this server's Logs tab.",
            compose: r###"name: mumble
services:
  mumble:
    image: mumblevoip/mumble-server:latest
    container_name: mumble
    environment:
      MUMBLE_CONFIG_SERVERPASSWORD: "${SERVER_PASSWORD}"
    ports:
      - "64738:64738"
      - "64738:64738/udp"
    volumes:
      - ./data:/data
    mem_limit: 256m
    restart: unless-stopped
    labels:
      homelab.name: "Mumble"
      homelab.backup: "/data"
"###,
        },
        Template {
            id: "teamspeak",
            name: "TeamSpeak 3",
            category: "game",
            description: "Classic voice chat server for gaming groups (free licence: up to 32 people).",
            memory_gb: 0.1,
            ports: vec![p(9987, "udp"), p(30033, "tcp")],
            inputs: vec![],
            connect: "In TeamSpeak: Connections → Connect → 192.168.1.50. The first time, use the privilege key from this server's Logs tab (search for \"token=\") to become admin.",
            compose: r###"name: teamspeak
services:
  teamspeak:
    image: teamspeak:latest
    container_name: teamspeak
    environment:
      TS3SERVER_LICENSE: accept
    ports:
      - "9987:9987/udp"
      - "30033:30033"
    volumes:
      - ./data:/var/ts3server
    mem_limit: 256m
    restart: unless-stopped
    labels:
      homelab.name: "TeamSpeak"
      homelab.backup: "/var/ts3server"
"###,
        },
        Template {
            id: "luanti",
            name: "Luanti (Minetest)",
            category: "game",
            description: "Free, open-source block-building game like Minecraft, with lots of games and mods. Very light.",
            memory_gb: 0.3,
            ports: vec![p(30000, "udp")],
            inputs: vec![],
            connect: "In Luanti: Join Game → address 192.168.1.50, port 30000, pick a name and password, then Register.",
            compose: r###"name: luanti
services:
  luanti:
    image: lscr.io/linuxserver/luanti:latest
    container_name: luanti
    environment:
      PUID: "1000"
      PGID: "1000"
      TZ: Europe/London
      CLI_ARGS: "--gameid minetest"
    ports:
      - "30000:30000/udp"
    volumes:
      - ./data:/config/.minetest
    mem_limit: 1g
    restart: unless-stopped
    labels:
      homelab.name: "Luanti"
      homelab.backup: "/config/.minetest"
"###,
        },
    ];
    all.extend(more_games());
    all
}

/// A game server run with LinuxGSM's official Docker image
/// (gameservermanagers/gameserver:<short name>, https://linuxgsm.com). One image
/// that installs and updates the game through SteamCMD on first start.
#[allow(clippy::too_many_arguments)]
fn lgsm(id: &'static str, name: &'static str, short: &str, description: &'static str, memory_gb: f32, mem_limit: u32, ports: Vec<Port>, connect: &str) -> Template {
    let compose = format!(
        "name: {id}\n\
         services:\n  {id}:\n    image: gameservermanagers/gameserver:{short}\n    container_name: {id}\n\
         \x20   network_mode: host          # game servers need many ports; LinuxGSM's own setup\n\
         \x20   volumes:\n      - ./data:/data\n    mem_limit: {mem_limit}g\n    stop_grace_period: 1m\n    restart: unless-stopped\n\
         \x20   labels:\n      homelab.name: \"{name}\"\n      homelab.backup: \"skip\"   # the game files are many GB\n"
    );
    Template {
        id,
        name,
        category: "game",
        description,
        memory_gb,
        ports,
        inputs: vec![],
        connect: leak(format!(
            "{connect} The first start downloads the game (often 10–30 minutes): watch the Logs tab. Settings and saves are in /opt/homelab/{id}/data (not in nightly backups: the game files are too big)."
        )),
        compose: leak(compose),
    }
}

/// More games (0.8.4): LinuxGSM for Steam games, plus a few with their own images.
fn more_games() -> Vec<Template> {
    let src = |game: &str| format!("In {game}: open the console (~) and type  connect 192.168.1.50:27015  (or find it in the LAN tab of the server browser).");
    let mut v = vec![
        lgsm("gmod", "Garry's Mod", "gmod", "The sandbox physics game: build, mess about, or run game modes like Prop Hunt and TTT.", 2.0, 4, vec![p(27015, "udp"), p(27015, "tcp")], &src("Garry's Mod")),
        lgsm("tf2", "Team Fortress 2", "tf2", "Valve's classic class-based team shooter, with your own rules and maps.", 1.5, 3, vec![p(27015, "udp"), p(27015, "tcp")], &src("Team Fortress 2")),
        lgsm("l4d2", "Left 4 Dead 2", "l4d2", "Four-player co-op zombie shooter. Great with mods and custom campaigns.", 1.5, 3, vec![p(27015, "udp"), p(27015, "tcp")], &src("Left 4 Dead 2")),
        lgsm("l4d", "Left 4 Dead", "l4d", "The original four-player co-op zombie shooter.", 1.0, 2, vec![p(27015, "udp"), p(27015, "tcp")], &src("Left 4 Dead")),
        lgsm("css", "Counter-Strike: Source", "css", "Classic Counter-Strike on the Source engine. Light and fun for LAN nights.", 1.0, 2, vec![p(27015, "udp"), p(27015, "tcp")], &src("Counter-Strike: Source")),
        lgsm("cs16", "Counter-Strike 1.6", "cs", "The original Counter-Strike. Runs on almost anything.", 0.5, 1, vec![p(27015, "udp"), p(27015, "tcp")], &src("Counter-Strike 1.6")),
        lgsm("hl2dm", "Half-Life 2: Deathmatch", "hl2dm", "Gravity-gun deathmatch from Half-Life 2.", 0.5, 2, vec![p(27015, "udp"), p(27015, "tcp")], &src("Half-Life 2: Deathmatch")),
        lgsm("dods", "Day of Defeat: Source", "dods", "World War II team shooter on the Source engine.", 1.0, 2, vec![p(27015, "udp"), p(27015, "tcp")], &src("Day of Defeat: Source")),
        lgsm("bmdm", "Black Mesa: Deathmatch", "bmdm", "Deathmatch in the Half-Life remake Black Mesa.", 1.0, 2, vec![p(27015, "udp"), p(27015, "tcp")], &src("Black Mesa")),
        lgsm("nmrih", "No More Room in Hell", "nmrih", "Free co-op zombie survival for up to 8 players.", 1.0, 2, vec![p(27015, "udp"), p(27015, "tcp")], &src("No More Room in Hell")),
        lgsm("zps", "Zombie Panic! Source", "zps", "Free survivors-versus-zombies multiplayer.", 1.0, 2, vec![p(27015, "udp"), p(27015, "tcp")], &src("Zombie Panic! Source")),
        lgsm("fof", "Fistful of Frags", "fof", "Free Wild West shooter.", 0.5, 2, vec![p(27015, "udp"), p(27015, "tcp")], &src("Fistful of Frags")),
        lgsm("sven", "Sven Co-op", "sven", "Free co-op Half-Life: play the campaign together.", 0.5, 2, vec![p(27015, "udp"), p(27015, "tcp")], &src("Sven Co-op")),
        lgsm("doi", "Day of Infamy", "doi", "Tactical World War II shooter (from the Insurgency team).", 1.5, 3, vec![p(27015, "udp"), p(27015, "tcp")], &src("Day of Infamy")),
        lgsm("sandstorm", "Insurgency: Sandstorm", "inss", "Tense, realistic team shooter. Co-op against bots works well on a home server.", 3.0, 5, vec![p(27102, "udp"), p(27131, "udp")], "In Insurgency: Sandstorm: open the console (~) and type  open 192.168.1.50:27102"),
        lgsm("squad", "Squad", "squad", "Large-scale military teamwork shooter. Heavy: needs a strong server for many players.", 6.0, 10, vec![p(7787, "udp"), p(27165, "udp")], "In Squad: Server Browser → turn on \"Show empty\" and search for your server name (set in /opt/homelab/squad/data/serverfiles/SquadGame/ServerConfig/Server.cfg)."),
        lgsm("mordhau", "Mordhau", "mh", "Brutal medieval sword-fighting multiplayer.", 3.0, 5, vec![p(7777, "udp"), p(27015, "udp")], "In Mordhau: open the console (~) and type  open 192.168.1.50:7777"),
        lgsm("pavlov", "Pavlov VR", "pvr", "VR shooter (Counter-Strike-like modes, TTT and more).", 2.0, 4, vec![p(7777, "udp"), p(7778, "udp")], "In Pavlov: Server List → it appears under your server name (LAN players can filter by name)."),
        lgsm("kf2", "Killing Floor 2", "kf2", "Six-player co-op horde shooter.", 2.0, 4, vec![p(7777, "udp"), p(27015, "udp"), p(20560, "udp")], "In Killing Floor 2: open the console (~ or F3) and type  open 192.168.1.50"),
        lgsm("unturned", "Unturned", "unt", "Free zombie survival with crafting and bases.", 1.5, 3, vec![p(27015, "udp"), p(27016, "udp")], "In Unturned: Play → Servers → Connect, then enter 192.168.1.50 and port 27015."),
        lgsm("barotrauma", "Barotrauma", "bt", "Co-op submarine survival under an alien ocean. Chaotic and great with friends.", 1.0, 2, vec![p(27015, "udp"), p(27016, "udp")], "In Barotrauma: Join Server → Direct join → 192.168.1.50:27015."),
        lgsm("ark", "ARK: Survival Evolved", "ark", "Dinosaur survival. Very heavy: needs about 8 GB of memory and a lot of disk.", 8.0, 12, vec![p(7777, "udp"), p(7778, "udp"), p(27015, "udp")], "In ARK: Join ARK → Filter: Unofficial, Show password protected → search your server name. Or in Steam: View → Game Servers → Favourites → add 192.168.1.50:27015."),
        lgsm("dst", "Don't Starve Together", "dst", "Co-op survival in a strange, dark world. Needs a free server token from Klei.", 1.5, 3, vec![p(10999, "udp")], "Get a server token: in the game, Account → Game Servers → Add New Server, copy the token, and save it as /opt/homelab/dst/data/.klei/DoNotStarveTogether/Cluster_1/cluster_token.txt, then restart. Then find it in Browse Games under your server name."),
        lgsm("hurtworld", "Hurtworld", "hw", "Hardcore survival with vehicles and base raiding.", 2.0, 3, vec![p(12871, "udp"), p(12881, "udp")], "In Hurtworld: press F1 for the console and type  connect 192.168.1.50:12871"),
        lgsm("eco", "Eco", "eco", "Build a civilisation together without wrecking the planet. Players share an economy and laws.", 4.0, 6, vec![p(3000, "udp"), p(3001, "tcp")], "In Eco: New Game → Join → Direct connect: 192.168.1.50:3000."),
        lgsm("avorion", "Avorion", "av", "Co-op space sandbox: build ships block by block, trade and fight.", 2.0, 4, vec![p(27000, "udp"), p(27000, "tcp"), p(27003, "udp"), p(27020, "udp"), p(27021, "udp")], "In Avorion: Multiplayer → Find Games → LAN, or Direct join 192.168.1.50:27000."),
        lgsm("quakelive", "Quake Live", "ql", "Fast arena shooter (free with Steam).", 0.5, 1, vec![p(27960, "udp")], "In Quake Live: open the console (~) and type  connect 192.168.1.50:27960"),
        lgsm("vintagestory", "Vintage Story", "vints", "Deep, slower-paced survival sandbox (a bit like Minecraft, but tougher). Needs a game licence per player.", 2.0, 4, vec![p(42420, "tcp"), p(42420, "udp")], "In Vintage Story: Multiplayer → Add server → 192.168.1.50:42420."),
        lgsm("mta", "Multi Theft Auto", "mta", "Online multiplayer for GTA: San Andreas (racing, freeroam, roleplay).", 1.0, 2, vec![p(22003, "udp"), p(22005, "tcp"), p(22126, "udp")], "In Multi Theft Auto: Quick Connect → 192.168.1.50, port 22003."),
        lgsm("jc2mp", "Just Cause 2 Multiplayer", "jc2", "Chaotic online free-roam in Just Cause 2.", 1.0, 2, vec![p(7777, "udp")], "In JC2-MP: Server browser → Favourites → add 192.168.1.50:7777."),
        lgsm("warfork", "Warfork", "wf", "Free, fast arena shooter.", 0.5, 1, vec![p(44400, "udp")], "In Warfork: open the console and type  connect 192.168.1.50:44400"),
    ];
    v.extend(standalone_games());
    v
}

/// Games with their own Docker images.
fn standalone_games() -> Vec<Template> {
    vec![
        Template {
            id: "vanilla",
            name: "Minecraft (Vanilla)",
            category: "game",
            description: "Plain Minecraft Java, exactly like single-player. Latest version.",
            memory_gb: 3.0,
            ports: vec![p(25569, "tcp")],
            inputs: vec![
                input("MOTD", "Message of the day", "text", "Homelab Minecraft", false, ""),
                input("MAX_PLAYERS", "Max players", "number", "10", false, "1 to 100."),
                input("SEED", "World seed", "text", "", true, "Leave empty for a random world."),
            ],
            connect: "In Minecraft (latest version): Multiplayer → Add Server → 192.168.1.50:25569.",
            compose: r###"name: vanilla
services:
  vanilla:
    image: itzg/minecraft-server:latest
    container_name: vanilla
    environment:
      EULA: "TRUE"
      TYPE: VANILLA
      VERSION: LATEST
      MEMORY: 2G
      MOTD: "${MOTD}"
      MAX_PLAYERS: "${MAX_PLAYERS}"
      SEED: "${SEED}"
      TZ: Europe/London
    ports:
      - "25569:25565"
    volumes:
      - ./data:/data
    mem_limit: 3g
    stop_grace_period: 2m
    tty: true
    stdin_open: true
    restart: unless-stopped
    labels:
      homelab.name: "Minecraft (Vanilla)"
      homelab.backup: "/data"
"###,
        },
        Template {
            id: "fabric",
            name: "Minecraft (Fabric)",
            category: "game",
            description: "Minecraft with the Fabric mod loader: lots of light mods and great speed-up mods (add Lithium and FerriteCore in its Mods tab). Players need Fabric too.",
            memory_gb: 4.0,
            ports: vec![p(25570, "tcp")],
            inputs: vec![
                input("MOTD", "Message of the day", "text", "Homelab Fabric", false, ""),
                input("MAX_PLAYERS", "Max players", "number", "10", false, "1 to 100."),
                input("SEED", "World seed", "text", "", true, "Leave empty for a random world."),
            ],
            connect: "Players install Fabric for the same Minecraft version (or use the Modrinth App), then Multiplayer → Add Server → 192.168.1.50:25570. Add mods in this server's Mods tab (search, then Install), then restart.",
            compose: r###"name: fabric
services:
  fabric:
    image: itzg/minecraft-server:latest
    container_name: fabric
    environment:
      EULA: "TRUE"
      TYPE: FABRIC
      VERSION: LATEST
      MEMORY: 3G
      MOTD: "${MOTD}"
      MAX_PLAYERS: "${MAX_PLAYERS}"
      SEED: "${SEED}"
      TZ: Europe/London
    ports:
      - "25570:25565"
    volumes:
      - ./data:/data
    mem_limit: 4g
    stop_grace_period: 2m
    tty: true
    stdin_open: true
    restart: unless-stopped
    labels:
      homelab.name: "Minecraft (Fabric)"
      homelab.backup: "/data"
"###,
        },
        Template {
            id: "forge",
            name: "Minecraft (Forge)",
            category: "game",
            description: "Minecraft with the Forge mod loader, for the many big mods that use it. Players need Forge too.",
            memory_gb: 5.0,
            ports: vec![p(25571, "tcp")],
            inputs: vec![
                input("MOTD", "Message of the day", "text", "Homelab Forge", false, ""),
                input("MAX_PLAYERS", "Max players", "number", "10", false, "1 to 100."),
                input("SEED", "World seed", "text", "", true, "Leave empty for a random world."),
            ],
            connect: "Players install Forge for the same Minecraft version, then Multiplayer → Add Server → 192.168.1.50:25571. Add mods in this server's Mods tab, then restart.",
            compose: r###"name: forge
services:
  forge:
    image: itzg/minecraft-server:latest
    container_name: forge
    environment:
      EULA: "TRUE"
      TYPE: FORGE
      VERSION: LATEST
      MEMORY: 4G
      MOTD: "${MOTD}"
      MAX_PLAYERS: "${MAX_PLAYERS}"
      SEED: "${SEED}"
      TZ: Europe/London
    ports:
      - "25571:25565"
    volumes:
      - ./data:/data
    mem_limit: 5g
    stop_grace_period: 2m
    tty: true
    stdin_open: true
    restart: unless-stopped
    labels:
      homelab.name: "Minecraft (Forge)"
      homelab.backup: "/data"
"###,
        },
        Template {
            id: "tshock",
            name: "Terraria (TShock)",
            category: "game",
            description: "Vanilla Terraria with TShock: admin commands, permissions and plugins. Players use normal Terraria.",
            memory_gb: 1.0,
            ports: vec![p(7779, "tcp")],
            inputs: vec![],
            connect: "In Terraria: Multiplayer → Join via IP → 192.168.1.50, port 7779. The first time, the Logs tab shows a setup code: join and type /setup <code> to become admin.",
            compose: r###"name: tshock
services:
  tshock:
    image: ryshe/terraria:latest
    container_name: tshock
    command: ["-world", "/root/.local/share/Terraria/Worlds/world.wld", "-autocreate", "2"]
    ports:
      - "7779:7777"
    volumes:
      - ./worlds:/root/.local/share/Terraria/Worlds
    mem_limit: 2g
    tty: true
    stdin_open: true
    restart: unless-stopped
    labels:
      homelab.name: "Terraria (TShock)"
      homelab.backup: "/root/.local/share/Terraria/Worlds"
"###,
        },
        Template {
            id: "openttd",
            name: "OpenTTD",
            category: "game",
            description: "Free transport tycoon game: build railways, roads and shipping together. Tiny and runs on anything.",
            memory_gb: 0.2,
            ports: vec![p(3979, "tcp"), p(3979, "udp")],
            inputs: vec![],
            connect: "In OpenTTD: Multiplayer → Add Server → 192.168.1.50:3979.",
            compose: r###"name: openttd
services:
  openttd:
    image: bateau/openttd:latest
    container_name: openttd
    environment:
      loadgame: "last-autosave"
    ports:
      - "3979:3979/tcp"
      - "3979:3979/udp"
    volumes:
      - ./data:/home/openttd/.local/share/openttd
    mem_limit: 512m
    restart: unless-stopped
    labels:
      homelab.name: "OpenTTD"
      homelab.backup: "/home/openttd/.local/share/openttd"
"###,
        },
        Template {
            id: "veloren",
            name: "Veloren",
            category: "game",
            description: "Free, open-source multiplayer voxel RPG: explore, fight and craft together.",
            memory_gb: 2.0,
            ports: vec![p(14004, "tcp")],
            inputs: vec![],
            connect: "In Veloren: Multiplayer → server address 192.168.1.50 (port 14004).",
            compose: r###"name: veloren
services:
  veloren:
    image: registry.gitlab.com/veloren/veloren/server-cli:weekly
    container_name: veloren
    environment:
      RUST_BACKTRACE: "full"
    ports:
      - "14004:14004"
    volumes:
      - ./userdata:/opt/userdata
    mem_limit: 4g
    stdin_open: true
    tty: true
    restart: unless-stopped
    labels:
      homelab.name: "Veloren"
      homelab.backup: "/opt/userdata"
"###,
        },
        Template {
            id: "sonsoftheforest",
            name: "Sons of the Forest",
            category: "game",
            description: "Co-op survival horror on a cannibal island (up to 8 players). Runs the Windows server through Wine: heavy, about 8 GB.",
            memory_gb: 8.0,
            ports: vec![p(8766, "udp"), p(27016, "udp"), p(9700, "udp")],
            inputs: vec![],
            connect: "In Sons of the Forest: Multiplayer → Join → Dedicated, and find your server (or add 192.168.1.50:27016). Settings are in /opt/homelab/sonsoftheforest/game/userdata/dedicatedserver.cfg. The first start downloads the game: watch the Logs tab.",
            compose: r###"name: sonsoftheforest
services:
  sonsoftheforest:
    image: jammsen/sons-of-the-forest-dedicated-server:latest
    container_name: sonsoftheforest
    environment:
      PUID: "1000"
      PGID: "1000"
      ALWAYS_UPDATE_ON_START: "true"
      SKIP_NETWORK_ACCESSIBILITY_TEST: "true"
    ports:
      - "8766:8766/udp"
      - "27016:27016/udp"
      - "9700:9700/udp"
    volumes:
      - ./steamcmd:/steamcmd
      - ./game:/sonsoftheforest
      - ./winedata:/winedata
    mem_limit: 12g
    restart: unless-stopped
    labels:
      homelab.name: "Sons of the Forest"
      homelab.backup: "skip"
"###,
        },
        Template {
            id: "reforger",
            name: "Arma Reforger",
            category: "game",
            description: "Large-scale military sandbox (Conflict, Game Master and lots of workshop mods). Needs a strong server.",
            memory_gb: 6.0,
            ports: vec![p(2001, "udp"), p(17777, "udp")],
            inputs: vec![],
            connect: "In Arma Reforger: Multiplayer → Direct Join → 192.168.1.50:2001. The first start downloads the game: watch the Logs tab.",
            compose: r###"name: reforger
services:
  reforger:
    image: ghcr.io/acemod/arma-reforger:latest
    container_name: reforger
    environment:
      SERVER_PUBLIC_ADDRESS: "192.168.1.50"
      SERVER_PUBLIC_PORT: "2001"
      GAME_NAME: "Homelab Arma Reforger"
    ports:
      - "2001:2001/udp"
      - "17777:17777/udp"
    volumes:
      - ./configs:/reforger/Configs
      - ./profile:/home/profile
      - ./workshop:/reforger/workshop
    mem_limit: 10g
    restart: unless-stopped
    labels:
      homelab.name: "Arma Reforger"
      homelab.backup: "/reforger/Configs /home/profile"
"###,
        },
    ]
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub fn catalog_list() -> Vec<TemplateView> {
    let cfg = crate::settings::load();
    templates()
        .into_iter()
        .map(|mut t| {
            t.connect = leak(personalise(t.connect, &cfg));
            for i in &mut t.inputs {
                i.default = leak(personalise(i.default, &cfg));
            }
            TemplateView { x86_only: X86_ONLY.contains(&t.id), t }
        })
        .collect()
}

/// Game servers whose files only exist for Intel/AMD (x86-64) processors (SteamCMD
/// dedicated servers): they can't run on ARM servers like a Raspberry Pi.
/// Anything else that turns out to lack an ARM version is caught when it starts.
pub(crate) const X86_ONLY: &[&str] = &["valheim", "satisfactory", "zomboid", "enshrouded", "vrising", "corekeeper", "sevendays", "cs2", "teamspeak",
    // LinuxGSM (SteamCMD) and Wine-based servers
    "gmod", "tf2", "l4d2", "l4d", "css", "cs16", "hl2dm", "dods", "bmdm", "nmrih", "zps", "fof", "sven", "doi", "sandstorm", "squad", "mordhau", "pavlov", "kf2", "unturned", "barotrauma", "ark", "dst", "hurtworld", "eco", "avorion", "quakelive", "vintagestory", "mta", "jc2mp", "warfork", "sonsoftheforest", "reforger",
];

/// A template as the Add server page sees it.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TemplateView {
    #[serde(flatten)]
    t: Template,
    /// Needs an Intel/AMD (x86-64) server.
    x86_only: bool,
}

/// `uname -m` says ARM (Raspberry Pi, ARM servers)?
pub(crate) fn is_arm(arch: &str) -> bool {
    let a = arch.trim();
    a.starts_with("aarch64") || a.starts_with("arm")
}

/// The first run of 32+ hex characters in pasted text (a playit.gg secret key).
fn playit_key(text: &str) -> Option<&str> {
    let b = text.as_bytes();
    let mut start = None;
    for (i, c) in b.iter().enumerate().chain(std::iter::once((b.len(), &b' '))) {
        if c.is_ascii_hexdigit() {
            start.get_or_insert(i);
        } else if let Some(s) = start.take() {
            if i - s >= 32 {
                return Some(&text[s..i]);
            }
        }
    }
    None
}

/// Swap the default addresses in a template for the ones on the Settings page.
fn personalise(text: &str, cfg: &crate::settings::Settings) -> String {
    let mut out = text.replace(crate::settings::DEFAULT_LAN_IP, &cfg.lan_ip);
    out = if cfg.tailscale_ip.is_empty() {
        out.replace(&format!(" {}", crate::settings::DEFAULT_TAILSCALE_IP), "").replace(crate::settings::DEFAULT_TAILSCALE_IP, "")
    } else {
        out.replace(crate::settings::DEFAULT_TAILSCALE_IP, &cfg.tailscale_ip)
    };
    if !cfg.server_home.is_empty() {
        out = out.replace(crate::settings::DEFAULT_SERVER_HOME, &cfg.server_home);
    }
    out.replace("ssh -t debian", &format!("ssh -t {}", cfg.ssh_host))
}

/// Template text is `&'static str`; personalised copies are few and small.
fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

/// Extra setup steps run in the new server's folder (fixed scripts of ours).
fn post_install(id: &str) -> &'static str {
    match id {
        "immich" => r###"
fetch() { if command -v curl >/dev/null; then curl -fsSL --max-time 120 -o "$1" "$2"; else wget -q -T 120 -O "$1" "$2"; fi; }
fetch compose.yaml https://github.com/immich-app/immich/releases/latest/download/docker-compose.yml || { echo "Couldn't download Immich's install files." >&2; exit 1; }
fetch .env https://github.com/immich-app/immich/releases/latest/download/example.env || { echo "Couldn't download Immich's settings file." >&2; exit 1; }
sed -i "s/^DB_PASSWORD=.*/DB_PASSWORD=$(openssl rand -hex 16)/" .env
chmod 600 .env
if ! grep -qE '^\s+labels:' compose.yaml; then
python3 - <<'PY'
import re
out = []
for line in open("compose.yaml").read().split("\n"):
    out.append(line)
    m = re.match(r"^(\s+)container_name:\s*(\S+)", line)
    if m:
        ind = m.group(1)
        out += [ind + "labels:", ind + "  homelab.backup: skip"]
        if m.group(2) == "immich_server":
            out += [ind + "  homelab.name: Immich", ind + "  homelab.url: http://192.168.1.50:2283"]
open("compose.yaml", "w").write("\n".join(out))
PY
fi
"###,
        "qbittorrent" => r###"
mkdir -p config/qBittorrent
cat > config/qBittorrent/qBittorrent.conf <<'QBT'
[BitTorrent]
Session\DefaultSavePath=/downloads
Session\TempPath=/downloads/.incomplete
Session\TempPathEnabled=true

[Preferences]
Downloads\SavePath=/downloads
Downloads\TempPath=/downloads/.incomplete
Downloads\TempPathEnabled=true
WebUI\Port=8090
QBT
cat > config/qBittorrent/categories.json <<'QBT'
{
    "Movies": { "save_path": "/downloads/movies" },
    "Shows": { "save_path": "/downloads/shows" }
}
QBT
# Connect Jellyfin: add the downloads folder read-only (once), then restart it.
DL=$(grep -m1 '^DOWNLOADS_DIR=' .env | cut -d'"' -f2)
J=/opt/homelab/jellyfin/compose.yaml
if [ -n "$DL" ] && [ -f "$J" ] && ! grep -q ':/downloads' "$J"; then
  cp "$J" "$J.before-downloads"
  python3 - "$J" "$DL" <<'PY'
import re, sys
path, dl = sys.argv[1], sys.argv[2]
lines = open(path).read().split("\n")
out, done = [], False
for i, line in enumerate(lines):
    out.append(line)
    if not done and re.match(r"^\s+- .*:/media(\s|$)", line):
        indent = re.match(r"^(\s+)", line).group(1)
        out.append(f"{indent}- {dl}:/downloads:ro   # finished qBittorrent downloads (added by Homelab Manager)")
        done = True
if not done:
    for i, line in enumerate(out):
        if re.match(r"^\s{4}volumes:\s*$", line):
            out.insert(i + 1, f"      - {dl}:/downloads:ro   # finished qBittorrent downloads (added by Homelab Manager)")
            done = True
            break
if done:
    open(path, "w").write("\n".join(out))
PY
  (cd /opt/homelab/jellyfin && docker compose up -d >/dev/null 2>&1) || { mv "$J.before-downloads" "$J"; echo "qBittorrent is set up, but Jellyfin couldn't be connected, so its config was put back." >&2; }
fi
"###,
        _ => "",
    }
}

/// Validate one answer. Returns the value to put in .env.
fn check_value(i: &Input, raw: &str) -> Result<String, String> {
    let v = raw.trim();
    if v.is_empty() {
        return match (i.optional, i.default.is_empty()) {
            (true, _) => Ok(String::new()),                // e.g. "no password"
            (false, false) => Ok(i.default.to_string()),   // fall back to the default
            (false, true) => Err(format!("{} is required.", i.label)),
        };
    }
    match i.kind {
        "number" => {
            let n: u32 = v.parse().map_err(|_| format!("{} must be a number.", i.label))?;
            if n == 0 || n > 100 {
                return Err(format!("{} must be between 1 and 100.", i.label));
            }
            Ok(n.to_string())
        }
        "path" => {
            if v.starts_with('/') && v.len() < 200 && v.chars().all(|c| c.is_ascii_alphanumeric() || "/_.- ".contains(c)) && !v.contains("..") {
                Ok(v.to_string())
            } else {
                Err(format!("{} must be a full path like /home/you/Music (letters, numbers, / _ . -).", i.label))
            }
        }
        _ => {
            // .env-safe: no quotes, backslashes, $, # or control characters.
            if v.len() > 64 || v.chars().any(|c| c.is_control() || "\"'\\$#`".contains(c)) {
                return Err(format!("{} can't contain quotes, $, #, backslashes or line breaks (max 64 characters).", i.label));
            }
            Ok(v.to_string())
        }
    }
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn catalog_add(template: String, values: HashMap<String, String>, start: bool) -> Result<String, String> {
    let t = templates().into_iter().find(|t| t.id == template).ok_or("Unknown server type.")?;
    if X86_ONLY.contains(&t.id) {
        let arch = ssh::run("uname -m".into()).await.unwrap_or_default();
        if is_arm(&arch) {
            return Err(format!("{} only runs on Intel/AMD (x86) servers, and yours is ARM ({}).", t.name, arch.trim()));
        }
    }
    if !is_valid_id(t.id) {
        return Err("Bad template id.".into());
    }
    // Answers -> .env lines
    let mut env = String::new();
    for i in &t.inputs {
        let raw = values.get(i.key).map(String::as_str).unwrap_or("");
        // playit.gg's Copy buttons copy the whole `docker run …` / compose text: keep just the key.
        let raw = if i.key == "SECRET_KEY" { playit_key(raw).unwrap_or(raw) } else { raw };
        let mut v = check_value(i, raw)?;
        if i.key == "SERVER_PASS" && (v.len() < 5 || values.get("SERVER_NAME").is_some_and(|n| n.contains(&v))) {
            return Err("The Valheim password needs at least 5 characters and can't be part of the server name.".into());
        }
        if i.key == "ADMIN_PASSWORD" && v.is_empty() {
            v = "GENERATE".into(); // replaced on the server with a random one
        }
        env.push_str(&format!("{}=\"{}\"\n", i.key, v));
    }
    let paths: Vec<String> = t.inputs.iter().filter(|i| i.kind == "path").filter_map(|i| values.get(i.key).map(|v| v.trim().to_string())).collect();
    let port_checks: String = t
        .ports
        .iter()
        .map(|p| {
            let flag = if p.proto == "udp" { "u" } else { "t" };
            format!("ss -ln{flag}H \"sport = :{}\" | grep -q . && busy=\"$busy {}/{}\";\n", p.port, p.port, p.proto)
        })
        .collect();
    let creates = t.inputs.iter().any(|i| i.key == "DOWNLOADS_DIR");
    let path_checks: String = paths
        .iter()
        .map(|d| {
            if creates {
                format!("mkdir -p '{d}/movies' '{d}/shows' '{d}/.incomplete' || {{ echo \"Couldn't create {d} on the server.\" >&2; exit 1; }}\n")
            } else {
                format!("[ -d '{d}' ] || {{ echo \"The folder {d} doesn't exist on the server.\" >&2; exit 1; }}\n")
            }
        })
        .collect();
    let cfg = crate::settings::load();
    let compose = personalise(t.compose, &cfg);
    let post = personalise(post_install(t.id), &cfg);
    let connect = personalise(t.connect, &cfg);
    let id = t.id;
    let up = if start { "docker compose up -d" } else { "docker compose pull -q && docker compose up --no-start" };
    let script = format!(
        r#"
set -u
D=/opt/homelab/{id}
[ -e "$D" ] && {{ echo "{name} is already added (/opt/homelab/{id} exists)." >&2; exit 1; }}
{path_checks}busy=""
{port_checks}[ -n "$busy" ] && {{ echo "These ports are already in use by something else:$busy. Stop or remove that first." >&2; exit 1; }}
mkdir -p "$D" && cd "$D" || exit 1
cat > compose.yaml
umask 077
cat > .env <<'ENVEOF'
{env}ENVEOF
sed -i "s/^ADMIN_PASSWORD=\"GENERATE\"/ADMIN_PASSWORD=\"$(openssl rand -hex 8)\"/" .env
{post}
{up} >/tmp/hm-add.log 2>&1 || {{ if grep -qiE 'no matching manifest|exec format error' /tmp/hm-add.log; then cd / && rm -rf "$D"; echo "This one has no version for your server's processor ($(uname -m)). It needs an Intel/AMD (x86) server." >&2; exit 1; fi; tail -3 /tmp/hm-add.log >&2; echo "Couldn't start {name}. Its files are in $D." >&2; exit 1; }}
echo OK
"#,
        name = t.name
    );
    // The compose file goes in through stdin; the script itself is passed as `bash -c`.
    let remote = format!("bash -c {}", shell_quote(&script));
    ssh::run_with_input(remote, compose.into_bytes()).await?;
    Ok(format!(
        "{} added{}. {}",
        t.name,
        if start { " and starting (the first start downloads it, which can take a few minutes)" } else { "" },
        connect
    ))
}

/// Folder names the app already uses for itself.
pub(crate) const RESERVED: &[&str] = &["backups", "bin", "status", "trash"];

/// Make the compose project name match the folder, so the app can find and
/// control it: drop any top-level `name:` and put ours first.
fn with_project_name(id: &str, compose: &str) -> String {
    let body: Vec<&str> = compose.lines().filter(|l| !l.starts_with("name:")).collect();
    format!("name: {id}\n{}\n", body.join("\n").trim_end())
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// "Your own compose file": put a pasted compose.yaml (and optional .env) in
/// /opt/homelab/<id>/, check it with `docker compose config`, check its ports,
/// then start it. If any check fails, the new folder is removed again.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn catalog_add_custom(id: String, compose: String, env: String, start: bool) -> Result<String, String> {
    let id = id.trim().to_lowercase();
    if !is_valid_id(&id) || id.len() > 32 {
        return Err("The name can only use lowercase letters, numbers, - and _ (max 32 characters).".into());
    }
    if RESERVED.contains(&id.as_str()) {
        return Err(format!("\"{id}\" is used by the app itself. Pick another name."));
    }
    if compose.len() > 100_000 || env.len() > 20_000 || compose.contains('\0') || env.contains('\0') {
        return Err("That file is too big.".into());
    }
    if !compose.lines().any(|l| l.trim_end() == "services:") {
        return Err("That doesn't look like a compose file: it needs a \"services:\" section.".into());
    }
    let compose = with_project_name(&id, &compose.replace("\r\n", "\n"));
    let env_b64 = base64(env.replace("\r\n", "\n").as_bytes());
    let up = if start { "docker compose up -d" } else { "docker compose pull -q && docker compose up --no-start" };
    let script = format!(
        r##"
set -u
D=/opt/homelab/{id}
[ -e "$D" ] && {{ echo "There's already a server called {id}. Pick another name." >&2; exit 1; }}
mkdir -p "$D" && cd "$D" || exit 1
fail() {{ cd / && rm -rf "$D"; echo "$1" >&2; exit 1; }}
cat > compose.yaml
umask 077
printf '%s' '{env_b64}' | base64 -d > .env
docker compose config -q 2>/tmp/hm-cfg.log || fail "That compose file has a problem: $(tail -3 /tmp/hm-cfg.log)"
PORTS_PY=$(cat <<'PY'
import json, sys
c = json.load(sys.stdin)
for s in (c.get("services") or {{}}).values():
    for p in s.get("ports") or []:
        if isinstance(p, dict) and p.get("published"):
            print(str(p["published"]).split("-")[0] + "/" + p.get("protocol", "tcp"))
PY
)
busy=""
for pp in $(docker compose config --format json 2>/dev/null | python3 -c "$PORTS_PY" 2>/dev/null); do
  port=${{pp%/*}}; proto=${{pp#*/}}
  [ "$proto" = udp ] && f=u || f=t
  ss -ln${{f}}H "sport = :$port" | grep -q . && busy="$busy $pp"
done
[ -n "$busy" ] && fail "These ports are already in use by something else:$busy. Change them in the file, or stop what uses them."
{up} >/tmp/hm-add.log 2>&1 || {{ if grep -qiE 'no matching manifest|exec format error' /tmp/hm-add.log; then cd / && rm -rf "$D"; echo "This one has no version for your server's processor ($(uname -m)). It needs an Intel/AMD (x86) server." >&2; exit 1; fi; tail -3 /tmp/hm-add.log >&2; echo "Couldn't start it. Its files are in $D." >&2; exit 1; }}
echo OK
"##
    );
    let remote = format!("bash -c {}", shell_quote(&script));
    ssh::run_with_input(remote, compose.into_bytes()).await?;
    Ok(format!(
        "{id} added{}. It's in /opt/homelab/{id} and gets backups, logs, updates and alerts like the others.",
        if start { " and starting (the first start downloads it, which can take a few minutes)" } else { "" }
    ))
}

/// Single-quote a string for the remote shell.
fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Stop a server and move its folder to /opt/homelab/.trash/<id>-<date>.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn catalog_remove(id: String) -> Result<String, String> {
    if !is_valid_id(&id) {
        return Err("Bad server name.".into());
    }
    let dir = crate::docker::stack_dir(&id).await?;
    if !dir.starts_with("/opt/homelab/") {
        // A server living in its own folder: stop and remove its containers, leave its files alone.
        ssh::run(format!("cd {} && docker compose -p {id} down >/dev/null 2>&1; true", crate::docker::sh_q(&dir))).await?;
        return Ok(format!("Removed {id} from the app and stopped it. Its folder {dir} is untouched; run docker compose up -d there to bring it back."));
    }
    ssh::run_script(format!(
        r#"
set -u
D=/opt/homelab/{id}
[ -d "$D" ] || {{ echo "{id} isn't a server in /opt/homelab." >&2; exit 1; }}
cd "$D" && docker compose -p {id} down >/dev/null 2>&1
mkdir -p /opt/homelab/.trash
T=/opt/homelab/.trash/{id}-$(date +%Y%m%d-%H%M%S)
cd /opt/homelab && mv "$D" "$T" && echo "$T"
"#
    ))
    .await
    .map(|out| format!("Removed {id}. Its files are kept in {} in case you want them back.", out.trim().lines().last().unwrap_or("/opt/homelab/.trash")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_are_sane() {
        for t in templates().into_iter().filter(|t| !t.compose.is_empty()) {
            assert!(is_valid_id(t.id), "{}", t.id);
            assert!(t.compose.starts_with(&format!("name: {}\n", t.id)), "{} compose must start with its name", t.id);
            assert!(t.compose.contains(&format!("container_name: {}\n", t.id)), "{}", t.id);
            for i in &t.inputs {
                assert!(t.compose.contains(&format!("${{{}}}", i.key)), "{} uses {}", t.id, i.key);
            }
        }
    }

    #[test]
    fn playit_key_from_pasted_command() {
        let key = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"; // made up
        assert_eq!(playit_key(&format!("docker run --rm -it --net=host -e\nSECRET_KEY={key}\nghcr.io/playit-cloud/playit-agent:1.0")), Some(key));
        assert_eq!(playit_key(&format!("  - SECRET_KEY={key}")), Some(key));
        assert_eq!(playit_key(key), Some(key));
        assert_eq!(playit_key("nope"), None);
    }

    #[test]
    fn custom_compose() {
        let c = with_project_name("myapp", "name: other\nservices:\n  web:\n    image: nginx\n    container_name: web\n");
        assert!(c.starts_with("name: myapp\nservices:\n"));
        assert!(!c.contains("other"));
        assert!(c.contains("    container_name: web"));
        assert_eq!(base64(b"hello"), "aGVsbG8=");
        assert_eq!(base64(b"hi!"), "aGkh");
        assert_eq!(base64(b""), "");
    }

    #[test]
    fn values() {
        let pw = input("P", "Password", "password", "", false, "");
        assert!(check_value(&pw, "").is_err());
        assert!(check_value(&pw, "abc\"; rm").is_err());
        assert_eq!(check_value(&pw, "secret12").unwrap(), "secret12");
        let n = input("N", "Max", "number", "8", false, "");
        assert_eq!(check_value(&n, "").unwrap(), "8");
        assert!(check_value(&n, "500").is_err());
        let d = input("D", "Dir", "path", "/x", false, "");
        assert!(check_value(&d, "/home/you/Music").is_ok());
        assert!(check_value(&d, "../etc").is_err());
        assert!(check_value(&d, "/a/../b").is_err());
        let opt = input("O", "Opt", "password", "", true, "");
        assert_eq!(check_value(&opt, "").unwrap(), "");
        assert_eq!(shell_quote("a'b"), "'a'\\''b'");
    }
}
