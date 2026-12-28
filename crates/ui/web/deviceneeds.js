import { el, icon, getJson, postJson, toast } from "./dom.js";
import { allHooks, providers, savedFirst } from "./sources.js";
import { trustWindow } from "./hookdetail.js";
import { signInButton } from "./providers.js";

const servers = savedFirst("api/mcp?dir=~");
const signIns = new Map();
const POLL = 2000;
export const ON = ["runs", "not trusted", "runs through Claude", "runs through Cursor"];
const SERVER_ISSUE = { needs_login: "This MCP server needs a sign-in", failed: "This MCP server doesn’t start", pending: "This MCP server isn’t approved" };
const SIGN_IN_ELSEWHERE = { claude: "Sign in with /mcp in Claude Code", codex: "Run codex mcp login", opencode: "Run opencode mcp auth", grok: "Run grok mcp login", pi: "Run /login in Pi" };
const CHECKS = { products: "the sign-in", hooks: "the hooks", servers: "the MCP servers" };
export const note = (text, className = "muted small-text") => el("p", { className }, text);
const small = (label, name, onclick) => el("button", { type: "button", className: "small", ariaLabel: name, onclick }, label);
const progressText = (text, tone = "muted") => el("span", { className: `${tone} small-text`, role: "status" }, text);

export const refreshNeeds = () => Promise.all([providers, servers].map((source) => source.refresh().catch(() => null)));

export function needRow(need) {
  const end = el("span", { className: "agent-row-end" }, ...need.end().filter(Boolean));
  for (const button of end.querySelectorAll("button, a")) button.dataset.focusKey = `need:${need.key}`;
  return el("div", { className: "device-need", role: "listitem" }, icon("warn"), el("div", {}, el("span", { className: "role-name" }, need.name), el("span", { className: "muted small-text" }, need.about)), end);
}

export function deviceNeeds(holder, reload, draw) {
  const read = { products: null, hooks: null, servers: null };
  const errors = {};
  const signInParts = new Map();

  const load = async (what, promise, pick = (found) => found) => {
    try {
      read[what] = pick(await promise);
      delete errors[what];
    } catch (error) {
      errors[what] = error.message;
      ({ products: providers, hooks: allHooks, servers })[what].forget();
    }
    draw();
  };
  const productsOf = (found) => found.companies.flatMap((company) => company.products);
  const loadProducts = () => load("products", providers.get(), productsOf);
  const serversOf = (found) => {
    for (const server of found.servers) {
      for (const agent of Object.keys(SIGN_IN_ELSEWHERE)) if (server[agent]?.state !== "needs_login") signIns.delete(`${agent}:${server.name}`);
    }
    return found;
  };
  const loadServers = (fresh = false) => load("servers", fresh ? servers.refresh() : servers.get(), serversOf);

  const checkSignIn = async (agent, name, waited = "failed") => {
    const key = `${agent}:${name}`;
    if (!holder.isConnected) return void signIns.delete(key);
    try {
      const { jobs } = await getJson("api/mcp/jobs?dir=~");
      if (jobs.some((job) => job.agent === agent && job.name === name && job.state === "waiting")) return void setTimeout(() => checkSignIn(agent, name), POLL);
      await loadServers(true);
      const done = read.servers?.servers.find((server) => server.name === name)?.[agent]?.state !== "needs_login";
      if (done) signIns.delete(key);
      else signIns.set(key, waited);
    } catch (error) {
      signIns.set(key, waited);
      toast(error.message);
    }
    draw();
  };
  const signIn = async (agent, name) => {
    try {
      const { terminal } = await postJson("api/mcp/login", { dir: "~", agent, name });
      signIns.set(`${agent}:${name}`, terminal ? "terminal" : "waiting");
      if (!terminal) setTimeout(() => checkSignIn(agent, name), POLL);
      draw();
    } catch (error) {
      toast(error.message);
      draw();
    }
  };
  const again = (label, name, work) => small(label, name, async (event) => {
    event.currentTarget.disabled = true;
    await work();
  });

  const serverAction = (agent, server) => {
    const { state, remote, providerLogin } = server[agent];
    const progress = signIns.get(`${agent}:${server.name}`);
    if (progress === "waiting") return [progressText("Finish the sign-in in your browser")];
    if (progress === "terminal") return [progressText("Finish the sign-in in your terminal"), again("Check", `Check ${server.name} again`, () => checkSignIn(agent, server.name, "terminal"))];
    if (state === "needs_login" && remote && !providerLogin) {
      return [progress ? progressText("The sign-in didn’t finish", "warn") : null,
        again(progress ? "Try again" : "Sign in", `Sign in to ${server.name}`, () => signIn(agent, server.name))];
    }
    return [again("Check again", `Check ${server.name} again`, () => loadServers(true))];
  };

  const signInNeed = (agent) => {
    const product = read.products?.find((p) => p.id === agent.id);
    if (!product) return [];
    if (product.auth?.state === "signed_out") {
      if (!signInParts.has(agent.id)) {
        const status = progressText("");
        signInParts.set(agent.id, [status, signInButton(product, status, () => {
          signInParts.delete(agent.id);
          providers.forget();
          loadProducts();
        }, "Sign in")]);
      }
      return [{ key: "sign-in", name: "Sign in", about: `You’re signed out of ${agent.name}`,
        end: () => (product.path && product.login ? signInParts.get(agent.id) : [el("span", { className: "muted small-text" }, `Open ${agent.name} to sign in`)]) }];
    }
    if (product.status !== "error") return [];
    return [{ key: "status", name: agent.name, about: product.message ?? "It needs action", end: () => [el("a", { className: "button small", href: `#/providers/${encodeURIComponent(agent.company)}` }, "Open Providers")] }];
  };
  const hookNeeds = (agent, plugin) => (read.hooks?.hooks ?? []).filter((hook) => hook.source !== "project" && ON.includes(hook.agents[agent.id]) && (!plugin || hook.plugin === plugin.id)).flatMap((hook) => {
    const key = `${agent.id}:hook:${hook.id}`;
    if (hook.agents[agent.id] === "not trusted") {
      const context = { agents: read.hooks.agents, done: async (result) => {
        toast(result.next);
        await reload();
      } };
      return [{ key, name: hook.name, about: `${agent.name} skips this hook until you trust it`, end: () => [small("Trust", `Trust ${hook.name} in ${agent.name}`, () => trustWindow(context, hook))] }];
    }
    const broken = hook.problems.find((problem) => !problem.ok);
    return broken ? [{ key, name: hook.name, about: broken.text, end: () => [el("a", { className: "button small", href: `#/devices/hooks/at/${encodeURIComponent(hook.id)}/status`, ariaLabel: `Open the hook ${hook.name}` }, "Open hook")] }] : [];
  });
  const isFrom = (plugin, server, state) => server.name.startsWith(`plugin:${plugin.name}:`) || state.plugin === plugin.name || server.stack === `plugins/${plugin.name}`;
  const serverNeeds = (agent, plugin) => (read.servers?.servers ?? []).filter((server) => {
    const state = server[agent.id];
    return state?.copy !== false && SERVER_ISSUE[state?.state] && (!plugin || isFrom(plugin, server, state));
  }).map((server) => {
    const { state, remote, providerLogin, detail } = server[agent.id];
    const how = state === "needs_login" && (!remote || providerLogin) ? SIGN_IN_ELSEWHERE[agent.id] : detail;
    return { key: `${agent.id}:server:${server.name}`, name: server.name.replace(/^plugin:[^:]+:/, ""), about: [SERVER_ISSUE[state], how].filter(Boolean).join(". "), end: () => serverAction(agent.id, server) };
  });

  return {
    read,
    errors,
    needsOf: (agent, plugin = null) => [...signInNeed(agent), ...hookNeeds(agent, plugin), ...serverNeeds(agent, plugin)],
    reading: () => Object.keys(CHECKS).some((what) => !read[what] && !errors[what]),
    failed: () => Object.keys(CHECKS).filter((what) => errors[what]).map((what) => note(`whystack can’t check ${CHECKS[what]}: ${errors[what]}`, "warn")),
    start() {
      loadProducts().then(() => providers.get()).then((found) => found.cached && load("products", providers.refresh(), productsOf)).catch(() => null);
      load("hooks", allHooks.get());
      loadServers().then(() => read.servers?.cached && loadServers(true));
    },
  };
}
