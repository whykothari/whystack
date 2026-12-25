export const at = (tab, id) => `#/devices/${tab}/at/${encodeURIComponent(id)}`;
export const isOn = (item, agent = null) => (agent ? item.agents[agent] === "on" : Object.values(item.agents).includes("on"));

export function withTwins(items, names) {
  const same = Map.groupBy(items, (item) => item.name);
  return items.map((item) => ({ ...item, twin: same.get(item.name).length > 1 ? Object.keys(item.agents).map((id) => names.get(id) ?? id).join(", ") : "" }));
}
