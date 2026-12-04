// The server's addresses, as set on the Settings page. App loads them at start
// and after saving; components read them when they render.
export interface Addresses {
  lanIp: string;
  tailscaleIp: string;
  sshHost: string;
}

let current: Addresses = { lanIp: "", tailscaleIp: "", sshHost: "" };

export function setAddresses(a: Addresses) {
  current = { ...a };
}

export function addresses(): Addresses {
  return current;
}
