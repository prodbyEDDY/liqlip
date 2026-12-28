// Mock of `mcp` (docs/mcp.md): both agents are on this computer and connected.
//   ?mock-mcp=none    no agent is installed
//   ?mock-mcp=mixed   one was disconnected by the user (Connect brings it back), one has broken settings
import type { McpAgentLink, McpAgentState, McpStatus } from "../types";
import type { Args } from "./clips";
import { fail, flags } from "./bus";
import { currentSettings } from "./settings";

const mode = typeof location !== "undefined" ? new URLSearchParams(location.search).get("mock-mcp") : null;
const agents: McpAgentLink[] =
  mode === "none"
    ? [{ agent: "claude_code", state: "missing" }, { agent: "codex", state: "missing" }]
    : mode === "mixed"
      ? [{ agent: "claude_code", state: "disconnected" }, { agent: "codex", state: "failed" }]
      : [{ agent: "claude_code", state: "connected" }, { agent: "codex", state: "connected" }];

function status(): McpStatus {
  if (flags.error) throw fail("failed", "mock-error");
  const seen = (state: McpAgentState): McpAgentState => (currentSettings().mcp.enabled || state === "missing" ? state : "off");
  const server = { command: "C:\\Users\\Anna\\AppData\\Local\\Liqlip\\liqlip.exe", args: ["--mcp"] };
  return { agents: agents.map((a) => ({ ...a, state: seen(a.state) })), config: JSON.stringify({ mcpServers: { liqlip: server } }, null, 2) };
}

export const mcpHandlers: Record<string, (args: Args) => unknown> = {
  mcp_status: status,
  mcp_connect: ({ agent }) => {
    const link = agents.find((a) => a.agent === agent);
    if (link?.state === "disconnected") link.state = "connected";
    return status();
  },
};
