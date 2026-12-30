(() => {
  const STORAGE_TOKEN = "tl_api_token";
  const STORAGE_PROJECT = "tl_project";
  const STORAGE_VIEW = "tl_view";
  const STORAGE_AUTHOR = "tl_author";
  const STORAGE_INSPECTOR = "tl_inspector";
  const STORAGE_SIDEBAR = "tl_sidebar";
  const STORAGE_THEME = "tl_theme";
  const narrowViewportQuery = window.matchMedia("(max-width: 980px)");

  const STATES = [
    "open",
    "processing",
    "review",
    "blocked",
    "deferred",
    "done",
    "closed",
    "cancelled",
  ];
  const STATE_LABELS = {
    open: "Open",
    processing: "In Progress",
    review: "In Review",
    blocked: "Blocked",
    deferred: "Deferred",
    done: "Done",
    closed: "Closed",
    cancelled: "Cancelled",
  };
  const STATE_ORDER = Object.fromEntries(STATES.map((s, i) => [s, i]));
  const PRIO_LABELS = ["P0 · Critical", "P1 · High", "P2 · Normal", "P3 · Low", "P4", "P5 · Backlog"];
  const RELATION_TYPES = ["parent", "blocked_by", "relates_to", "duplicates", "discovered_from"];
  const BUILTIN_TYPES = new Set(["task", "bug", "feature", "epic", "chore", "docs", "question"]);
  const TERMINAL_STATES = new Set(["done", "closed", "cancelled"]);
  const UNTAGGED_KEY = "__untagged__";

  const state = {
    token: localStorage.getItem(STORAGE_TOKEN) || "",
    projects: [],
    projectId: localStorage.getItem(STORAGE_PROJECT) || "",
    allProjectIssues: [],
    issues: [],
    graph: null,
    view: ["board", "table", "tags", "graph", "activity"].includes(localStorage.getItem(STORAGE_VIEW))
      ? localStorage.getItem(STORAGE_VIEW)
      : "board",
    preset: "all", // all | ready | working | review | paused | mine
    selectedTags: [],
    tagSearch: "",
    tagSort: "count", // count | active | alpha | recent
    tagStatusFilter: "all", // all | active | done
    tagIssueSearch: "",
    selectedIssueId: null,
    selectedIssueDetail: null,
    sidebarOpen: narrowViewportQuery.matches
      ? false
      : localStorage.getItem(STORAGE_SIDEBAR) !== "false",
    inspectorOpen: localStorage.getItem(STORAGE_INSPECTOR) !== "false",
    filtersOpen: false,
    sortKey: "priority",
    sortDir: "asc",
    filters: {
      q: "",
      state: "",
      priority: "",
      issue_type: "",
      tag: "",
      assignee: "",
      unassigned: false,
      created_by: "",
      source_repo: "",
      discovered_from_session: "",
      pr_id: "",
      session_id: "",
      machine_name: "",
      meta: "",
    },
  };

  // DOM refs
  const statusDot = document.getElementById("server-status");
  const projectSelect = document.getElementById("project-select");
  const sidebar = document.getElementById("sidebar");
  const sidebarBackdrop = document.getElementById("sidebar-backdrop");
  const sidebarProjects = document.getElementById("sidebar-projects");
  const sidebarViews = document.getElementById("sidebar-views");
  const breadcrumb = document.getElementById("breadcrumb");
  const viewTabs = document.getElementById("view-tabs");
  const btnViewBoard = document.getElementById("btn-view-board");
  const btnViewTable = document.getElementById("btn-view-table");
  const btnViewTags = document.getElementById("btn-view-tags");
  const btnViewGraph = document.getElementById("btn-view-graph");
  const btnViewActivity = document.getElementById("btn-view-activity");
  const tagCountEl = document.getElementById("tag-count");
  const tagDatalist = document.getElementById("project-tag-options");
  const btnRefresh = document.getElementById("btn-refresh");
  const btnAuth = document.getElementById("btn-auth");
  const btnAuthor = document.getElementById("btn-author");
  const btnNewIssue = document.getElementById("btn-new-issue");
  const btnNewProject = document.getElementById("btn-new-project");
  const btnToggleFilters = document.getElementById("btn-toggle-filters");
  const btnToggleTheme = document.getElementById("btn-toggle-theme");
  const btnToggleInspector = document.getElementById("btn-toggle-inspector");
  const btnToggleSidebar = document.getElementById("btn-toggle-sidebar");
  const btnCloseSidebar = document.getElementById("btn-close-sidebar");
  const filterBadge = document.getElementById("filter-badge");
  const filterBar = document.getElementById("filter-bar");
  const activeFiltersEl = document.getElementById("active-filters");
  const bannerEl = document.getElementById("banner");
  const issueCountEl = document.getElementById("issue-count");
  const boardView = document.getElementById("board-view");
  const tableView = document.getElementById("table-view");
  const tableBody = document.getElementById("table-body");
  const tagsView = document.getElementById("tags-view");
  const graphView = document.getElementById("graph-view");
  const graphCanvas = document.getElementById("graph-canvas");
  const activityView = document.getElementById("activity-view");
  const activityFeed = document.getElementById("activity-feed");
  const detailView = document.getElementById("issue-detail-view");
  const emptyStateEl = document.getElementById("empty-state");
  const inspector = document.getElementById("inspector");
  const inspectorContent = document.getElementById("inspector-content");

  const createDialog = document.getElementById("create-dialog");
  const createForm = document.getElementById("create-form");
  const createClose = document.getElementById("create-close");
  const createCancel = document.getElementById("create-cancel");
  const createError = document.getElementById("create-error");

  const projectDialog = document.getElementById("project-dialog");
  const projectForm = document.getElementById("project-form");
  const projectClose = document.getElementById("project-close");
  const projectCancel = document.getElementById("project-cancel");
  const projectError = document.getElementById("project-error");

  const authDialog = document.getElementById("auth-dialog");
  const authForm = document.getElementById("auth-form");
  const authInput = document.getElementById("auth-token-input");
  const authError = document.getElementById("auth-error");
  const authClear = document.getElementById("auth-clear");
  const authClose = document.getElementById("auth-close");

  const filterInputs = {
    q: document.getElementById("filter-q"),
    state: document.getElementById("filter-state"),
    priority: document.getElementById("filter-priority"),
    issue_type: document.getElementById("filter-type"),
    tag: document.getElementById("filter-tag"),
    assignee: document.getElementById("filter-assignee"),
    unassigned: document.getElementById("filter-unassigned"),
    created_by: document.getElementById("filter-created-by"),
    source_repo: document.getElementById("filter-source-repo"),
    discovered_from_session: document.getElementById("filter-discovered-session"),
    pr_id: document.getElementById("filter-pr"),
    session_id: document.getElementById("filter-session"),
    machine_name: document.getElementById("filter-machine"),
    meta: document.getElementById("filter-meta"),
  };

  let filterDebounceTimer = null;

  function el(tag, attrs = {}, ...children) {
    const node = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) {
      if (v === null || v === undefined || v === false) continue;
      if (k === "class") node.className = v;
      else if (k.startsWith("on") && typeof v === "function") {
        node.addEventListener(k.slice(2).toLowerCase(), v);
      } else if (k === "value" && ("value" in node)) {
        node.value = String(v);
      } else if (k === "selected" && node.tagName === "OPTION") {
        node.selected = Boolean(v);
      } else {
        node.setAttribute(k, String(v));
      }
    }
    for (const child of children.flat()) {
      if (child === null || child === undefined || child === false) continue;
      node.append(typeof child === "string" ? document.createTextNode(child) : child);
    }
    return node;
  }

  function statusDotEl(st) {
    return el("span", { class: `status-dot st-${st}`, title: STATE_LABELS[st] || st });
  }

  function hashPaletteIndex(str) {
    const s = String(str || "").trim().toLowerCase();
    let h = 2166136261;
    for (let i = 0; i < s.length; i++) {
      h ^= s.charCodeAt(i);
      h = Math.imul(h, 16777619);
    }
    return (h >>> 0) % 12;
  }

  function typeColorClass(issueType) {
    const norm = String(issueType || "task").trim().toLowerCase();
    return BUILTIN_TYPES.has(norm) ? `type-${norm}` : `pal-${hashPaletteIndex(`type:${norm}`)}`;
  }

  function tagColorClass(tag) {
    return `pal-${hashPaletteIndex(tag)}`;
  }

  function typePillEl(issueType, opts = {}) {
    const label = String(issueType || "task");
    const cls = `pill pill-type ${typeColorClass(label)}${opts.clickable ? " clickable-pill" : ""}`;
    const attrs = {
      class: cls,
      title: opts.title || (opts.clickable ? `Filter by type ${label}` : `Type: ${label}`),
    };
    if (opts.onClick) attrs.onClick = opts.onClick;
    return el("span", attrs, el("span", { class: "color-dot" }), label);
  }

  function tagPillEl(tag, opts = {}) {
    const label = String(tag || "");
    const cls = `pill pill-tag ${tagColorClass(label)}${opts.clickable ? " clickable-pill" : ""}`;
    const attrs = {
      class: cls,
      title: opts.title || (opts.clickable ? `Filter by tag ${label}` : label),
    };
    if (opts.onClick) attrs.onClick = opts.onClick;
    return el(
      "span",
      attrs,
      el("span", { class: "color-dot" }),
      opts.prefix ? `${opts.prefix}${label}` : label,
      opts.suffix ? el("span", { style: "opacity:0.75;font-size:10.5px;" }, opts.suffix) : null
    );
  }

  function computeTagStats(issues) {
    const map = new Map();
    const untagged = [];
    for (const issue of issues || []) {
      const tags = issue.tags || [];
      if (tags.length === 0) {
        untagged.push(issue);
        continue;
      }
      const isDone = TERMINAL_STATES.has(issue.state);
      const ts = new Date(issue.updated_at).getTime() || 0;
      for (const raw of tags) {
        const t = String(raw);
        let entry = map.get(t);
        if (!entry) {
          entry = {
            tag: t,
            total: 0,
            active: 0,
            done: 0,
            highPrio: 0,
            latestUpdated: issue.updated_at,
            latestTs: ts,
            issues: [],
          };
          map.set(t, entry);
        }
        entry.total++;
        if (isDone) entry.done++;
        else {
          entry.active++;
          if (issue.priority <= 1) entry.highPrio++;
        }
        if (ts > entry.latestTs) {
          entry.latestTs = ts;
          entry.latestUpdated = issue.updated_at;
        }
        entry.issues.push(issue);
      }
    }
    const tags = [...map.values()];
    return { tags, map, untagged };
  }

  function updateTagDatalist() {
    if (!tagDatalist) return;
    const { tags } = computeTagStats(state.allProjectIssues);
    if (tagCountEl) tagCountEl.textContent = String(tags.length);
    tagDatalist.innerHTML = "";
    for (const t of [...tags].sort((a, b) => a.tag.localeCompare(b.tag))) {
      tagDatalist.append(el("option", { value: t.tag }));
    }
  }

  function openTagView(tag) {
    state.selectedIssueId = null;
    state.selectedIssueDetail = null;
    state.selectedTags = tag ? [tag] : [];
    state.tagStatusFilter = "all";
    state.tagIssueSearch = "";
    setView("tags");
  }

  function avatarEl(name) {
    const letter = (name || "?").trim().charAt(0).toUpperCase() || "?";
    return el("span", { class: "avatar-mini", title: name || "Unknown" }, letter);
  }

  function showBanner(msg) {
    if (!msg) {
      bannerEl.classList.add("hidden");
      bannerEl.textContent = "";
    } else {
      bannerEl.textContent = msg;
      bannerEl.classList.remove("hidden");
    }
  }

  function updateAuthorAvatar() {
    const author = localStorage.getItem(STORAGE_AUTHOR) || "";
    btnAuthor.textContent = author ? author.charAt(0).toUpperCase() : "?";
    btnAuthor.title = author ? `Author: ${author} (click to change)` : "Set author identity";
  }

  function getAuthor(promptIfMissing = true) {
    let author = localStorage.getItem(STORAGE_AUTHOR) || "";
    if (!author && promptIfMissing) {
      author = window.prompt("Enter your author / agent name:", "web-user") || "";
      author = author.trim();
      if (author) {
        localStorage.setItem(STORAGE_AUTHOR, author);
        updateAuthorAvatar();
      }
    }
    return author;
  }

  function formatRelTime(iso) {
    if (!iso) return "";
    const diff = Date.now() - new Date(iso).getTime();
    if (Number.isNaN(diff)) return iso;
    const sec = Math.max(0, Math.floor(diff / 1000));
    if (sec < 60) return "just now";
    const min = Math.floor(sec / 60);
    if (min < 60) return `${min}m ago`;
    const hr = Math.floor(min / 60);
    if (hr < 24) return `${hr}h ago`;
    const day = Math.floor(hr / 24);
    if (day < 30) return `${day}d ago`;
    return new Date(iso).toLocaleDateString(undefined, { month: "short", day: "numeric" });
  }

  function formatShortDate(iso) {
    if (!iso) return "-";
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return iso;
    return d.toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" });
  }

  function formatDateTime(iso) {
    if (!iso) return "-";
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return iso;
    return d.toLocaleString(undefined, {
      month: "short",
      day: "numeric",
      hour: "2-digit",
      minute: "2-digit",
    });
  }

  function parseKvString(raw) {
    const out = {};
    for (const part of (raw || "").split(",")) {
      const trimmed = part.trim();
      if (!trimmed) continue;
      const idx = trimmed.indexOf("=");
      if (idx <= 0) {
        throw new Error(`Invalid metadata '${trimmed}': expected key=value`);
      }
      out[trimmed.slice(0, idx).trim()] = trimmed.slice(idx + 1).trim();
    }
    return out;
  }

  // Safe lightweight Markdown renderer (no innerHTML injection)
  function renderInlineMarkdown(text) {
    const nodes = [];
    const regex = /(`[^`]+`|https?:\/\/[^\s)]+)/g;
    let last = 0;
    let m;
    while ((m = regex.exec(text)) !== null) {
      if (m.index > last) nodes.push(text.slice(last, m.index));
      const tok = m[0];
      if (tok.startsWith("`") && tok.endsWith("`")) {
        nodes.push(el("code", {}, tok.slice(1, -1)));
      } else {
        nodes.push(
          el(
            "a",
            { class: "prop-link", href: tok, target: "_blank", rel: "noopener noreferrer" },
            tok
          )
        );
      }
      last = regex.lastIndex;
    }
    if (last < text.length) nodes.push(text.slice(last));
    return nodes;
  }

  function renderMarkdown(raw) {
    const frag = document.createDocumentFragment();
    const lines = (raw || "").split(/\r?\n/);
    let i = 0;
    while (i < lines.length) {
      const line = lines[i];
      if (!line.trim()) {
        i++;
        continue;
      }
      if (line.trim().startsWith("```")) {
        i++;
        const codeLines = [];
        while (i < lines.length && !lines[i].trim().startsWith("```")) {
          codeLines.push(lines[i]);
          i++;
        }
        i++;
        frag.append(el("pre", {}, codeLines.join("\n")));
        continue;
      }
      const heading = line.match(/^(#{1,4})\s+(.*)$/);
      if (heading) {
        const lvl = Math.min(4, Math.max(2, heading[1].length));
        frag.append(el(`h${lvl}`, {}, ...renderInlineMarkdown(heading[2])));
        i++;
        continue;
      }
      if (/^\s*[-*]\s+/.test(line)) {
        const items = [];
        while (i < lines.length && /^\s*[-*]\s+/.test(lines[i])) {
          const itemText = lines[i].replace(/^\s*[-*]\s+/, "");
          if (itemText.startsWith("[ ] ")) {
            items.push(el("li", {}, "☐ ", ...renderInlineMarkdown(itemText.slice(4))));
          } else if (itemText.startsWith("[x] ") || itemText.startsWith("[X] ")) {
            items.push(el("li", {}, "☑ ", ...renderInlineMarkdown(itemText.slice(4))));
          } else {
            items.push(el("li", {}, ...renderInlineMarkdown(itemText)));
          }
          i++;
        }
        frag.append(el("ul", {}, ...items));
        continue;
      }
      const para = [];
      while (
        i < lines.length &&
        lines[i].trim() &&
        !lines[i].trim().startsWith("```") &&
        !/^#{1,4}\s+/.test(lines[i]) &&
        !/^\s*[-*]\s+/.test(lines[i])
      ) {
        para.push(lines[i]);
        i++;
      }
      frag.append(el("p", {}, ...renderInlineMarkdown(para.join(" "))));
    }
    return frag;
  }

  function openAuthModal(errMsg = "") {
    authInput.value = state.token;
    if (errMsg) {
      authError.textContent = errMsg;
      authError.classList.remove("hidden");
    } else {
      authError.classList.add("hidden");
      authError.textContent = "";
    }
    if (!authDialog.open) authDialog.showModal();
    authInput.focus();
  }

  async function apiFetch(path, options = {}) {
    if (!state.token) {
      openAuthModal("Please enter your API token to continue.");
      throw new Error("Missing API token");
    }
    const headers = {
      Authorization: `Bearer ${state.token}`,
      ...(options.headers || {}),
    };
    let body = options.body;
    if (body !== undefined && typeof body !== "string" && !(body instanceof FormData)) {
      headers["Content-Type"] = "application/json";
      body = JSON.stringify(body);
    }
    const resp = await fetch(`/api/v1${path}`, {
      method: options.method || "GET",
      headers,
      body,
    });
    if (resp.status === 401) {
      openAuthModal("Invalid or expired API token (401 Unauthorized).");
      throw new Error("Unauthorized");
    }
    if (!resp.ok) {
      const text = await resp.text();
      throw new Error(`HTTP ${resp.status}: ${text}`);
    }
    if (resp.status === 204) return null;
    return resp.json();
  }

  async function checkHealth() {
    try {
      const resp = await fetch("/health");
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      const data = await resp.json();
      statusDot.title = `Connected (v${data.version})`;
      statusDot.className = "rail-status-dot ok";
    } catch {
      statusDot.title = "Disconnected";
      statusDot.className = "rail-status-dot err";
    }
  }

  function currentProject() {
    return state.projects.find((p) => p.id === state.projectId) || null;
  }

  function renderSidebarProjects() {
    sidebarProjects.innerHTML = "";
    projectSelect.innerHTML = "";

    if (state.projects.length === 0) {
      projectSelect.append(el("option", { value: "" }, "No projects"));
      projectSelect.disabled = true;
      sidebarProjects.append(el("div", { class: "muted", style: "padding:4px 8px;font-size:12px;" }, "No projects yet"));
      return;
    }

    projectSelect.disabled = false;
    for (const p of state.projects) {
      projectSelect.append(el("option", { value: p.id }, `${p.name} (${p.id})`));
      const isActive = p.id === state.projectId;
      const group = el("div", { class: "project-group" });

      group.append(
        el(
          "button",
          {
            type: "button",
            class: `nav-item${isActive && !state.selectedIssueId ? " active" : ""}`,
            onClick: () => selectProject(p.id),
          },
          el("span", { class: "nav-icon" }, "◫"),
          el("span", { class: "nav-label" }, p.name || p.id),
          isActive ? el("span", { class: "nav-count" }, String(state.allProjectIssues.length)) : null
        )
      );

      // Show active/recent open & in-progress issues nested under the active project (like screenshot)
      if (isActive && state.allProjectIssues.length > 0) {
        const recent = [...state.allProjectIssues]
          .filter((i) => !["done", "closed", "cancelled"].includes(i.state))
          .sort((a, b) => new Date(b.updated_at) - new Date(a.updated_at))
          .slice(0, 5);
        if (recent.length > 0) {
          group.append(
            el(
              "div",
              { class: "project-sub-issues" },
              ...recent.map((issue) =>
                el(
                  "button",
                  {
                    type: "button",
                    class: `sub-issue-item${state.selectedIssueId === issue.id ? " active" : ""}`,
                    title: `${issue.id}: ${issue.title}`,
                    onClick: () => {
                      closeSidebarIfNarrow();
                      openIssueDetail(issue.id);
                    },
                  },
                  statusDotEl(issue.state),
                  el("span", { class: "sub-issue-title" }, issue.title)
                )
              )
            )
          );
        }
      }

      sidebarProjects.append(group);
    }
    projectSelect.value = state.projectId;
  }

  function updateSidebarCounts() {
    const all = state.allProjectIssues;
    document.getElementById("count-all").textContent = String(all.length);
    document.getElementById("count-working").textContent = String(
      all.filter((i) => i.state === "processing").length
    );
    document.getElementById("count-review").textContent = String(
      all.filter((i) => i.state === "review").length
    );
    document.getElementById("count-paused").textContent = String(
      all.filter((i) => i.state === "blocked" || i.state === "deferred").length
    );

    sidebarViews.querySelectorAll(".nav-item[data-preset]").forEach((btn) => {
      btn.classList.toggle("active", !state.selectedIssueId && btn.dataset.preset === state.preset);
    });
  }

  async function selectProject(projectId) {
    closeSidebarIfNarrow();
    state.projectId = projectId;
    state.selectedIssueId = null;
    state.selectedIssueDetail = null;
    state.selectedTags = [];
    state.tagSearch = "";
    state.tagIssueSearch = "";
    state.graph = null;
    localStorage.setItem(STORAGE_PROJECT, projectId);
    await loadIssues();
    connectEventStream();
  }

  async function loadProjects() {
    showBanner("");
    const projects = await apiFetch("/projects");
    state.projects = projects;
    if (projects.length === 0) {
      state.projectId = "";
      state.allProjectIssues = [];
      state.issues = [];
      renderSidebarProjects();
      render();
      return;
    }
    const exists = projects.some((p) => p.id === state.projectId);
    state.projectId = exists ? state.projectId : projects[0].id;
    localStorage.setItem(STORAGE_PROJECT, state.projectId);
    await loadIssues();
    connectEventStream();
  }

  function buildIssuesQuery() {
    const f = state.filters;
    const qs = new URLSearchParams({ limit: "500" });
    if (f.state) {
      qs.set("state", f.state);
    } else {
      qs.set("include_closed", "true");
    }
    if (f.q.trim()) qs.set("q", f.q.trim());
    if (f.priority !== "") qs.set("priority", f.priority);
    if (f.issue_type.trim()) qs.set("issue_type", f.issue_type.trim());
    if (f.tag.trim()) qs.set("tag", f.tag.trim());
    if (f.unassigned) {
      qs.set("unassigned", "true");
    } else if (f.assignee.trim()) {
      qs.set("assignee", f.assignee.trim());
    }
    if (f.created_by.trim()) qs.set("created_by", f.created_by.trim());
    if (f.source_repo.trim()) qs.set("source_repo", f.source_repo.trim());
    if (f.discovered_from_session.trim()) {
      qs.set("discovered_from_session", f.discovered_from_session.trim());
    }
    if (f.pr_id.trim()) qs.set("pr_id", f.pr_id.trim());
    if (f.session_id.trim()) qs.set("session_id", f.session_id.trim());
    if (f.machine_name.trim()) qs.set("machine_name", f.machine_name.trim());
    if (f.meta.trim()) qs.set("meta", f.meta.trim());
    return qs;
  }

  function hasActiveFilters() {
    const f = state.filters;
    return Boolean(
      f.q.trim() ||
        f.state ||
        f.priority !== "" ||
        f.issue_type.trim() ||
        f.tag.trim() ||
        f.assignee.trim() ||
        f.unassigned ||
        f.created_by.trim() ||
        f.source_repo.trim() ||
        f.discovered_from_session.trim() ||
        f.pr_id.trim() ||
        f.session_id.trim() ||
        f.machine_name.trim() ||
        f.meta.trim()
    );
  }

  function renderFilterChips() {
    activeFiltersEl.innerHTML = "";
    const f = state.filters;
    const chips = [];
    const addChip = (label, clearFn, extraClass = "", hasDot = false) =>
      chips.push({ label, clearFn, extraClass, hasDot });

    if (f.q.trim()) addChip(`q="${f.q.trim()}"`, () => { f.q = ""; filterInputs.q.value = ""; });
    if (f.state) addChip(`status=${f.state}`, () => { f.state = ""; filterInputs.state.value = ""; });
    if (f.priority !== "") addChip(`priority=P${f.priority}`, () => { f.priority = ""; filterInputs.priority.value = ""; });
    if (f.issue_type.trim()) {
      addChip(
        `type=${f.issue_type.trim()}`,
        () => { f.issue_type = ""; filterInputs.issue_type.value = ""; },
        `pill-type ${typeColorClass(f.issue_type.trim())}`,
        true
      );
    }
    if (f.tag.trim()) {
      addChip(
        `tag=${f.tag.trim()}`,
        () => { f.tag = ""; filterInputs.tag.value = ""; },
        `pill-tag ${tagColorClass(f.tag.trim())}`,
        true
      );
    }
    if (f.unassigned) addChip("unassigned", () => { f.unassigned = false; filterInputs.unassigned.checked = false; filterInputs.assignee.disabled = false; });
    else if (f.assignee.trim()) addChip(`assignee=${f.assignee.trim()}`, () => { f.assignee = ""; filterInputs.assignee.value = ""; });
    if (f.created_by.trim()) addChip(`created_by=${f.created_by.trim()}`, () => { f.created_by = ""; filterInputs.created_by.value = ""; });
    if (f.source_repo.trim()) addChip(`repo=${f.source_repo.trim()}`, () => { f.source_repo = ""; filterInputs.source_repo.value = ""; });
    if (f.discovered_from_session.trim()) addChip(`discovered_session=${f.discovered_from_session.trim()}`, () => { f.discovered_from_session = ""; filterInputs.discovered_from_session.value = ""; });
    if (f.pr_id.trim()) addChip(`pr=${f.pr_id.trim()}`, () => { f.pr_id = ""; filterInputs.pr_id.value = ""; });
    if (f.session_id.trim()) addChip(`session=${f.session_id.trim()}`, () => { f.session_id = ""; filterInputs.session_id.value = ""; });
    if (f.machine_name.trim()) addChip(`machine=${f.machine_name.trim()}`, () => { f.machine_name = ""; filterInputs.machine_name.value = ""; });
    if (f.meta.trim()) addChip(`meta=${f.meta.trim()}`, () => { f.meta = ""; filterInputs.meta.value = ""; });

    if (chips.length > 0) {
      filterBadge.textContent = String(chips.length);
      filterBadge.classList.remove("hidden");
    } else {
      filterBadge.classList.add("hidden");
    }

    if (chips.length === 0 || state.selectedIssueId) {
      activeFiltersEl.classList.add("hidden");
      return;
    }

    activeFiltersEl.classList.remove("hidden");
    for (const c of chips) {
      activeFiltersEl.append(
        el(
          "span",
          { class: `filter-chip${c.extraClass ? ` ${c.extraClass}` : ""}` },
          c.hasDot ? el("span", { class: "color-dot" }) : null,
          c.label,
          el(
            "button",
            {
              type: "button",
              "aria-label": `Remove filter ${c.label}`,
              onClick: () => {
                c.clearFn();
                loadIssues();
              },
            },
            "×"
          )
        )
      );
    }

    activeFiltersEl.append(
      el(
        "button",
        {
          type: "button",
          class: "btn btn-ghost btn-sm",
          onClick: () => {
            clearAllFilters();
            loadIssues();
          },
        },
        "Clear all"
      )
    );
  }

  function clearAllFilters() {
    Object.assign(state.filters, {
      q: "",
      state: "",
      priority: "",
      issue_type: "",
      tag: "",
      assignee: "",
      unassigned: false,
      created_by: "",
      source_repo: "",
      discovered_from_session: "",
      pr_id: "",
      session_id: "",
      machine_name: "",
      meta: "",
    });
    for (const [k, input] of Object.entries(filterInputs)) {
      if (k === "unassigned") input.checked = false;
      else input.value = "";
    }
    filterInputs.assignee.disabled = false;
  }

  function applyQuickFilter(key, val) {
    state.selectedIssueId = null;
    state.selectedIssueDetail = null;
    state.preset = "all";
    state.filters[key] = val;
    if (filterInputs[key]) filterInputs[key].value = val;
    loadIssues();
  }

  async function loadIssues() {
    renderFilterChips();
    if (!state.projectId) {
      state.allProjectIssues = [];
      state.issues = [];
      render();
      return;
    }
    showBanner("");
    try {
      const pid = encodeURIComponent(state.projectId);
      const allPromise = apiFetch(`/projects/${pid}/issues?include_closed=true&limit=500`);

      let filteredPromise;
      if (state.preset === "ready") {
        const qs = new URLSearchParams({ limit: "100" });
        if (state.filters.issue_type.trim()) qs.set("issue_type", state.filters.issue_type.trim());
        if (state.filters.tag.trim()) qs.set("tag", state.filters.tag.trim());
        if (state.filters.meta.trim()) qs.set("meta", state.filters.meta.trim());
        filteredPromise = apiFetch(`/projects/${pid}/issues/ready?${qs}`);
      } else if (hasActiveFilters()) {
        filteredPromise = apiFetch(`/projects/${pid}/issues?${buildIssuesQuery()}`);
      } else {
        filteredPromise = null;
      }

      const allIssues = await allPromise;
      state.allProjectIssues = allIssues;

      let issues = filteredPromise ? await filteredPromise : [...allIssues];
      if (state.preset === "working") {
        issues = issues.filter((i) => i.state === "processing");
      } else if (state.preset === "review") {
        issues = issues.filter((i) => i.state === "review");
      } else if (state.preset === "paused") {
        issues = issues.filter((i) => i.state === "blocked" || i.state === "deferred");
      } else if (state.preset === "mine") {
        const me = getAuthor(false);
        issues = me ? issues.filter((i) => i.assignee === me) : [];
      }
      state.issues = issues;

      if (state.view === "graph") {
        state.graph = await apiFetch(`/projects/${pid}/graph`);
      }

      if (state.selectedIssueId) {
        try {
          state.selectedIssueDetail = await apiFetch(
            `/issues/${encodeURIComponent(state.selectedIssueId)}`
          );
        } catch {
          state.selectedIssueId = null;
          state.selectedIssueDetail = null;
        }
      }

      updateSidebarCounts();
      updateTagDatalist();
      renderSidebarProjects();
      render();
    } catch (err) {
      if (err.message !== "Unauthorized" && err.message !== "Missing API token") {
        showBanner(`Failed to load issues: ${err.message}`);
      }
    }
  }

  function setView(view) {
    state.view = ["board", "table", "tags", "graph", "activity"].includes(view) ? view : "board";
    state.selectedIssueId = null;
    state.selectedIssueDetail = null;
    localStorage.setItem(STORAGE_VIEW, state.view);

    for (const [v, btn] of [
      ["board", btnViewBoard],
      ["table", btnViewTable],
      ["tags", btnViewTags],
      ["graph", btnViewGraph],
      ["activity", btnViewActivity],
    ]) {
      const active = state.view === v;
      btn.classList.toggle("active", active);
      btn.setAttribute("aria-pressed", String(active));
    }

    document.getElementById("rail-issues").classList.toggle("active", state.view === "board" || state.view === "table");
    const railTags = document.getElementById("rail-tags");
    if (railTags) railTags.classList.toggle("active", state.view === "tags");
    document.getElementById("rail-graph").classList.toggle("active", state.view === "graph");
    document.getElementById("rail-activity").classList.toggle("active", state.view === "activity");

    if (state.view === "graph" && state.projectId && !state.graph) {
      loadIssues();
    } else {
      renderSidebarProjects();
      render();
    }
  }

  function parseIssueNum(id) {
    const idx = id.lastIndexOf("-");
    if (idx === -1) return Number.MAX_SAFE_INTEGER;
    const n = Number(id.slice(idx + 1));
    return Number.isNaN(n) ? Number.MAX_SAFE_INTEGER : n;
  }

  function getSortedIssues(issues) {
    const dir = state.sortDir === "asc" ? 1 : -1;
    return [...issues].sort((a, b) => {
      let cmp = 0;
      switch (state.sortKey) {
        case "id":
          cmp = parseIssueNum(a.id) - parseIssueNum(b.id) || a.id.localeCompare(b.id);
          break;
        case "priority":
          cmp = a.priority - b.priority || parseIssueNum(a.id) - parseIssueNum(b.id);
          break;
        case "state":
          cmp = (STATE_ORDER[a.state] ?? 99) - (STATE_ORDER[b.state] ?? 99);
          break;
        case "type":
          cmp = String(a.issue_type).localeCompare(String(b.issue_type));
          break;
        case "title":
          cmp = a.title.localeCompare(b.title);
          break;
        case "assignee":
          cmp = (a.assignee || "").localeCompare(b.assignee || "");
          break;
        case "updated_at":
          cmp = new Date(a.updated_at).getTime() - new Date(b.updated_at).getTime();
          break;
      }
      return cmp * dir;
    });
  }

  function renderPrPill(issue) {
    if (!issue.pr_id && !issue.pr_url) return null;
    const label = issue.pr_id || "PR";
    if (issue.pr_url) {
      return el(
        "a",
        {
          class: "pill pill-pr",
          href: issue.pr_url,
          target: "_blank",
          rel: "noopener noreferrer",
          onClick: (e) => e.stopPropagation(),
        },
        label
      );
    }
    return el("span", { class: "pill pill-pr" }, label);
  }

  function renderBreadcrumb() {
    breadcrumb.innerHTML = "";
    const proj = currentProject();
    const projLabel = proj ? proj.name || proj.id : "Tasklist";
    if (state.selectedIssueId) {
      breadcrumb.append(
        el(
          "button",
          {
            type: "button",
            class: "breadcrumb-btn",
            onClick: () => closeIssueDetail(),
          },
          `← ${projLabel}`
        ),
        el("span", { class: "breadcrumb-sep" }, "›"),
        el("span", { class: "breadcrumb-id" }, state.selectedIssueId)
      );
      viewTabs.classList.add("hidden");
    } else {
      breadcrumb.append(el("span", { class: "breadcrumb-project" }, projLabel));
      viewTabs.classList.remove("hidden");
    }
  }

  // ==================== Board View ====================
  function renderBoard() {
    boardView.innerHTML = "";
    const grouped = Object.fromEntries(STATES.map((s) => [s, []]));
    for (const issue of state.issues) {
      if (grouped[issue.state]) grouped[issue.state].push(issue);
    }

    // Show core active columns always, and only show empty terminal/extra columns if they have issues or no preset narrows them
    const visibleStates = STATES.filter((st) => {
      if (["open", "processing", "review", "deferred", "done"].includes(st)) return true;
      return grouped[st].length > 0;
    });

    for (const st of visibleStates) {
      const colIssues = grouped[st].sort(
        (a, b) => a.priority - b.priority || parseIssueNum(a.id) - parseIssueNum(b.id)
      );
      const cards =
        colIssues.length === 0
          ? [el("div", { class: "col-empty" }, "No issues")]
          : colIssues.map((issue) =>
              el(
                "article",
                {
                  class: "issue-card",
                  "data-issue-id": issue.id,
                  draggable: "true",
                  onClick: () => openIssueDetail(issue.id),
                  onDragstart: (e) => {
                    e.dataTransfer.setData("text/plain", issue.id);
                    e.currentTarget.classList.add("dragging");
                  },
                  onDragend: (e) => {
                    e.currentTarget.classList.remove("dragging");
                  },
                },
                el(
                  "div",
                  { class: "card-top" },
                  el(
                    "div",
                    { style: "display:flex;align-items:center;gap:6px;min-width:0;" },
                    el("span", { class: `prio-pill p-${issue.priority}` }, `P${issue.priority}`),
                    el("span", { class: "issue-id" }, issue.id)
                  ),
                  typePillEl(issue.issue_type, {
                    clickable: true,
                    onClick: (e) => {
                      e.stopPropagation();
                      applyQuickFilter("issue_type", issue.issue_type);
                    },
                  })
                ),
                el("h3", { class: "card-title" }, issue.title),
                el(
                  "div",
                  { class: "card-footer" },
                  issue.assignee
                    ? el("span", { class: "avatar-chip" }, avatarEl(issue.assignee), issue.assignee)
                    : null,
                  issue.source_repo
                    ? el(
                        "span",
                        {
                          class: "pill pill-repo clickable-pill",
                          title: `Filter by repo ${issue.source_repo}`,
                          onClick: (e) => {
                            e.stopPropagation();
                            applyQuickFilter("source_repo", issue.source_repo);
                          },
                        },
                        issue.source_repo
                      )
                    : null,
                  renderPrPill(issue),
                  ...(issue.tags || []).slice(0, 3).map((t) =>
                    tagPillEl(t, {
                      clickable: true,
                      title: `Filter by tag ${t}`,
                      onClick: (e) => {
                        e.stopPropagation();
                        applyQuickFilter("tag", t);
                      },
                    })
                  )
                )
              )
            );

      boardView.append(
        el(
          "div",
          {
            class: "kanban-col",
            "data-state": st,
            onDragover: (e) => {
              e.preventDefault();
              e.currentTarget.classList.add("drag-over");
            },
            onDragleave: (e) => {
              e.currentTarget.classList.remove("drag-over");
            },
            onDrop: async (e) => {
              e.preventDefault();
              e.currentTarget.classList.remove("drag-over");
              const issueId = e.dataTransfer.getData("text/plain");
              if (!issueId) return;
              const existing = state.allProjectIssues.find((i) => i.id === issueId);
              if (existing && existing.state === st) return;
              try {
                await apiFetch(`/issues/${encodeURIComponent(issueId)}`, {
                  method: "PATCH",
                  body: { state: st },
                });
                await loadIssues();
              } catch (err) {
                showBanner(`Failed to move ${issueId}: ${err.message}`);
              }
            },
          },
          el(
            "div",
            { class: "kanban-col-header" },
            el(
              "span",
              { class: "kanban-col-title" },
              statusDotEl(st),
              STATE_LABELS[st] || st,
              el("span", { class: "col-count" }, String(colIssues.length))
            ),
            el(
              "button",
              {
                type: "button",
                class: "btn-icon-xs",
                title: `New issue in ${STATE_LABELS[st] || st}`,
                onClick: () => openCreateDialog(st),
              },
              "+"
            )
          ),
          el("div", { class: "kanban-cards" }, ...cards)
        )
      );
    }
  }

  // ==================== Table View ====================
  function renderTable() {
    tableBody.innerHTML = "";
    const sorted = getSortedIssues(state.issues);

    document.querySelectorAll(".issues-table thead th[data-sort]").forEach((th) => {
      const key = th.getAttribute("data-sort");
      th.setAttribute(
        "aria-sort",
        key === state.sortKey ? (state.sortDir === "asc" ? "ascending" : "descending") : "none"
      );
    });

    for (const issue of sorted) {
      tableBody.append(
        el(
          "tr",
          { "data-issue-id": issue.id, onClick: () => openIssueDetail(issue.id) },
          el("td", {}, el("span", { class: "issue-id" }, issue.id)),
          el("td", {}, el("span", { class: `prio-pill p-${issue.priority}` }, `P${issue.priority}`)),
          el(
            "td",
            {},
            el("span", { class: "status-cell" }, statusDotEl(issue.state), STATE_LABELS[issue.state] || issue.state)
          ),
          el(
            "td",
            {},
            typePillEl(issue.issue_type, {
              clickable: true,
              onClick: (e) => {
                e.stopPropagation();
                applyQuickFilter("issue_type", issue.issue_type);
              },
            })
          ),
          el("td", { style: "font-weight:500;" }, issue.title),
          el(
            "td",
            {},
            issue.assignee
              ? el("span", { class: "avatar-chip" }, avatarEl(issue.assignee), issue.assignee)
              : el("span", { class: "muted" }, "—")
          ),
          el(
            "td",
            {},
            issue.source_repo
              ? el("span", { class: "pill pill-repo" }, issue.source_repo)
              : el("span", { class: "muted" }, "—")
          ),
          el(
            "td",
            {},
            el(
              "div",
              { class: "card-footer" },
              ...(issue.tags || []).slice(0, 3).map((t) =>
                tagPillEl(t, {
                  clickable: true,
                  title: `Filter by tag ${t}`,
                  onClick: (e) => {
                    e.stopPropagation();
                    applyQuickFilter("tag", t);
                  },
                })
              )
            )
          ),
          el("td", { class: "muted", title: formatDateTime(issue.updated_at) }, formatRelTime(issue.updated_at))
        )
      );
    }
  }

  // ==================== Tags View ====================
  function sortTagEntries(entries) {
    const list = [...entries];
    switch (state.tagSort) {
      case "active":
        return list.sort((a, b) => b.active - a.active || b.total - a.total || a.tag.localeCompare(b.tag));
      case "alpha":
        return list.sort((a, b) => a.tag.localeCompare(b.tag));
      case "recent":
        return list.sort((a, b) => b.latestTs - a.latestTs || a.tag.localeCompare(b.tag));
      case "count":
      default:
        return list.sort((a, b) => b.total - a.total || a.tag.localeCompare(b.tag));
    }
  }

  async function renameTagPrompt(tag) {
    const next = window.prompt(`Rename or merge tag "${tag}" into:`, tag);
    if (next === null) return;
    const trimmed = next.trim().toLowerCase();
    if (!trimmed || trimmed === tag.toLowerCase()) return;
    try {
      await apiFetch(
        `/projects/${encodeURIComponent(state.projectId)}/tags/${encodeURIComponent(tag)}`,
        { method: "PATCH", body: { new_tag: trimmed } }
      );
      state.selectedTags = state.selectedTags.map((t) => (t === tag ? trimmed : t));
      state.selectedTags = [...new Set(state.selectedTags)];
      if (state.filters.tag.trim().toLowerCase() === tag.toLowerCase()) {
        state.filters.tag = trimmed;
        filterInputs.tag.value = trimmed;
      }
      await loadIssues();
    } catch (err) {
      showBanner(`Failed to rename tag: ${err.message}`);
    }
  }

  async function deleteTagPrompt(tag, count) {
    if (!window.confirm(`Remove tag "${tag}" from ${count} issue${count === 1 ? "" : "s"}?`)) {
      return;
    }
    try {
      await apiFetch(
        `/projects/${encodeURIComponent(state.projectId)}/tags/${encodeURIComponent(tag)}`,
        { method: "DELETE" }
      );
      state.selectedTags = state.selectedTags.filter((t) => t !== tag);
      if (state.filters.tag.trim().toLowerCase() === tag.toLowerCase()) {
        state.filters.tag = "";
        filterInputs.tag.value = "";
      }
      await loadIssues();
    } catch (err) {
      showBanner(`Failed to delete tag: ${err.message}`);
    }
  }

  function renderTagsView() {
    tagsView.innerHTML = "";
    const { tags, map, untagged } = computeTagStats(state.allProjectIssues);

    // Prune any selected tag that no longer exists (except untagged sentinel)
    state.selectedTags = state.selectedTags.filter(
      (t) => t === UNTAGGED_KEY || map.has(t)
    );

    const q = state.tagSearch.trim().toLowerCase();
    const filteredTags = sortTagEntries(
      q ? tags.filter((t) => t.tag.toLowerCase().includes(q)) : tags
    );

    // Overview Grid when no tag is selected
    if (state.selectedTags.length === 0) {
      const taggedIssueCount = state.allProjectIssues.length - untagged.length;
      const searchInput = el("input", {
        type: "search",
        class: "filter-input",
        placeholder: "Search tags…",
        "aria-label": "Search tags",
        value: state.tagSearch,
        onInput: (e) => {
          state.tagSearch = e.target.value;
          const pos = e.target.selectionStart;
          renderTagsView();
          const next = tagsView.querySelector('input[type="search"]');
          if (next) {
            next.focus();
            if (pos !== null) next.setSelectionRange(pos, pos);
          }
        },
      });
      const sortSelect = el(
        "select",
        {
          class: "filter-input",
          "aria-label": "Sort tags",
          onChange: (e) => {
            state.tagSort = e.target.value;
            renderTagsView();
          },
        },
        el("option", { value: "count", selected: state.tagSort === "count" }, "Most issues"),
        el("option", { value: "active", selected: state.tagSort === "active" }, "Most active"),
        el("option", { value: "alpha", selected: state.tagSort === "alpha" }, "A → Z"),
        el("option", { value: "recent", selected: state.tagSort === "recent" }, "Recently updated")
      );

      const cards = filteredTags.map((t) => {
        const pct = t.total > 0 ? Math.round((t.done / t.total) * 100) : 0;
        return el(
          "button",
          {
            type: "button",
            class: `tag-card ${tagColorClass(t.tag)}`,
            onClick: () => {
              state.selectedTags = [t.tag];
              state.tagStatusFilter = "all";
              state.tagIssueSearch = "";
              renderTagsView();
            },
          },
          el(
            "div",
            { class: "tag-card-top" },
            tagPillEl(t.tag),
            el("span", { class: "nav-count" }, `${t.total} ${t.total === 1 ? "issue" : "issues"}`)
          ),
          el(
            "div",
            { class: "tag-progress", title: `${pct}% done` },
            el("div", { class: "tag-progress-fill", style: `width:${pct}%` })
          ),
          el(
            "div",
            { class: "tag-card-stats" },
            el("span", {}, `${t.active} active · ${t.done} done`),
            t.highPrio > 0
              ? el("span", { class: "prio-pill p-1" }, `${t.highPrio} P0/P1`)
              : null
          ),
          el(
            "div",
            { class: "tag-card-meta" },
            el("span", {}, `Updated ${formatRelTime(t.latestUpdated)}`),
            el("span", {}, `${pct}%`)
          )
        );
      });

      if (untagged.length > 0 && (!q || "untagged".includes(q))) {
        const untaggedDone = untagged.filter((i) => TERMINAL_STATES.has(i.state)).length;
        const untaggedActive = untagged.length - untaggedDone;
        const pct = Math.round((untaggedDone / untagged.length) * 100);
        cards.push(
          el(
            "button",
            {
              type: "button",
              class: "tag-card",
              onClick: () => {
                state.selectedTags = [UNTAGGED_KEY];
                state.tagStatusFilter = "all";
                state.tagIssueSearch = "";
                renderTagsView();
              },
            },
            el(
              "div",
              { class: "tag-card-top" },
              el("span", { class: "pill" }, "Untagged"),
              el("span", { class: "nav-count" }, `${untagged.length} ${untagged.length === 1 ? "issue" : "issues"}`)
            ),
            el(
              "div",
              { class: "tag-progress" },
              el("div", { class: "tag-progress-fill", style: `width:${pct}%` })
            ),
            el("div", { class: "tag-card-stats" }, el("span", {}, `${untaggedActive} active · ${untaggedDone} done`)),
            el("div", { class: "tag-card-meta" }, el("span", {}, "Issues without tags"), el("span", {}, `${pct}%`))
          )
        );
      }

      const overview = el(
        "div",
        { class: "tags-overview" },
        el(
          "div",
          { class: "tags-toolbar" },
          el(
            "div",
            { class: "tags-heading" },
            el("h2", {}, "Tags"),
            el(
              "span",
              { class: "muted", style: "font-size:12.5px;" },
              `${tags.length} ${tags.length === 1 ? "tag" : "tags"} across ${taggedIssueCount} tagged issues` +
                (untagged.length > 0 ? ` · ${untagged.length} untagged` : "")
            )
          ),
          el("div", { class: "tags-controls" }, searchInput, sortSelect)
        ),
        cards.length > 0
          ? el("div", { class: "tags-grid" }, ...cards)
          : el(
              "div",
              { class: "empty-state" },
              q
                ? `No tags matching "${state.tagSearch}".`
                : "No tags in this project yet. Add tags when creating or inspecting an issue."
            )
      );
      tagsView.append(overview);
      return;
    }

    // Master-Detail view when one or more tags (or Untagged) are selected
    const isUntagged = state.selectedTags.includes(UNTAGGED_KEY);
    const activeTags = isUntagged ? [] : state.selectedTags;
    const singleTag = !isUntagged && activeTags.length === 1 ? activeTags[0] : null;

    let matchingIssues;
    if (isUntagged) {
      matchingIssues = [...untagged];
    } else {
      matchingIssues = state.allProjectIssues.filter((issue) => {
        const itags = issue.tags || [];
        return activeTags.every((t) => itags.includes(t));
      });
    }

    const activeCount = matchingIssues.filter((i) => !TERMINAL_STATES.has(i.state)).length;
    const doneCount = matchingIssues.length - activeCount;

    // Co-occurring tags across matchingIssues
    const coMap = new Map();
    if (!isUntagged) {
      for (const issue of matchingIssues) {
        for (const t of issue.tags || []) {
          if (!activeTags.includes(t)) {
            coMap.set(t, (coMap.get(t) || 0) + 1);
          }
        }
      }
    }
    const relatedTags = [...coMap.entries()]
      .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
      .slice(0, 12);

    // Filter within selected tag(s)
    let visibleIssues = matchingIssues;
    if (state.tagStatusFilter === "active") {
      visibleIssues = visibleIssues.filter((i) => !TERMINAL_STATES.has(i.state));
    } else if (state.tagStatusFilter === "done") {
      visibleIssues = visibleIssues.filter((i) => TERMINAL_STATES.has(i.state));
    }
    const iq = state.tagIssueSearch.trim().toLowerCase();
    if (iq) {
      visibleIssues = visibleIssues.filter(
        (i) =>
          i.id.toLowerCase().includes(iq) ||
          i.title.toLowerCase().includes(iq) ||
          String(i.issue_type).toLowerCase().includes(iq) ||
          (i.assignee || "").toLowerCase().includes(iq)
      );
    }
    visibleIssues = [...visibleIssues].sort(
      (a, b) => a.priority - b.priority || parseIssueNum(a.id) - parseIssueNum(b.id)
    );

    // Left tag sidebar
    const sidebarSearch = el("input", {
      type: "search",
      class: "filter-input",
      style: "width:100%;min-width:0;",
      placeholder: "Filter tags…",
      "aria-label": "Filter tags",
      value: state.tagSearch,
      onInput: (e) => {
        state.tagSearch = e.target.value;
        const pos = e.target.selectionStart;
        renderTagsView();
        const next = tagsView.querySelector(".tags-sidebar input[type='search']");
        if (next) {
          next.focus();
          if (pos !== null) next.setSelectionRange(pos, pos);
        }
      },
    });

    const sidebarList = el(
      "div",
      { class: "tags-sidebar-list" },
      ...filteredTags.map((t) => {
        const isSelected = activeTags.includes(t.tag);
        return el(
          "button",
          {
            type: "button",
            class: `tag-list-item ${tagColorClass(t.tag)}${isSelected ? " active" : ""}`,
            title: "Click to view tag (Shift+click to combine)",
            onClick: (e) => {
              if (e.shiftKey || e.metaKey || e.ctrlKey) {
                if (isUntagged) {
                  state.selectedTags = [t.tag];
                } else if (isSelected) {
                  state.selectedTags = state.selectedTags.filter((x) => x !== t.tag);
                } else {
                  state.selectedTags = [...state.selectedTags, t.tag];
                }
              } else {
                state.selectedTags = [t.tag];
              }
              state.tagIssueSearch = "";
              renderTagsView();
            },
          },
          el(
            "span",
            { class: "tag-list-item-name" },
            el("span", { class: "color-dot" }),
            t.tag
          ),
          el("span", { class: "nav-count" }, String(t.total))
        );
      }),
      untagged.length > 0 && (!q || "untagged".includes(q))
        ? el(
            "button",
            {
              type: "button",
              class: `tag-list-item${isUntagged ? " active" : ""}`,
              onClick: () => {
                state.selectedTags = [UNTAGGED_KEY];
                state.tagIssueSearch = "";
                renderTagsView();
              },
            },
            el("span", { class: "tag-list-item-name" }, el("span", { class: "color-dot" }), "Untagged"),
            el("span", { class: "nav-count" }, String(untagged.length))
          )
        : null
    );

    const tagSidebar = el(
      "aside",
      { class: "tags-sidebar", "aria-label": "All tags" },
      el(
        "div",
        { class: "tags-sidebar-top" },
        el(
          "button",
          {
            type: "button",
            class: "btn btn-ghost btn-sm",
            style: "justify-content:flex-start;",
            onClick: () => {
              state.selectedTags = [];
              state.tagIssueSearch = "";
              renderTagsView();
            },
          },
          `← All tags (${tags.length})`
        ),
        sidebarSearch
      ),
      sidebarList
    );

    // Right detail panel
    const selectedChips = isUntagged
      ? [el("span", { class: "filter-chip" }, "Untagged")]
      : activeTags.map((t) =>
          el(
            "span",
            { class: `filter-chip pill-tag ${tagColorClass(t)}` },
            el("span", { class: "color-dot" }),
            t,
            el(
              "button",
              {
                type: "button",
                "aria-label": `Remove ${t} from selection`,
                onClick: () => {
                  state.selectedTags = state.selectedTags.filter((x) => x !== t);
                  renderTagsView();
                },
              },
              "×"
            )
          )
        );

    const actionButtons = [];
    if (!isUntagged) {
      actionButtons.push(
        el(
          "button",
          {
            type: "button",
            class: "btn btn-primary btn-sm",
            onClick: () => openCreateDialog("open", activeTags),
          },
          "+ New issue"
        )
      );
    }
    if (singleTag) {
      actionButtons.push(
        el(
          "button",
          {
            type: "button",
            class: "btn btn-sm",
            onClick: () => {
              state.filters.tag = singleTag;
              filterInputs.tag.value = singleTag;
              state.preset = "all";
              setView("board");
              loadIssues();
            },
          },
          "Open in Board"
        ),
        el(
          "button",
          {
            type: "button",
            class: "btn btn-sm",
            onClick: () => {
              state.filters.tag = singleTag;
              filterInputs.tag.value = singleTag;
              state.preset = "all";
              setView("table");
              loadIssues();
            },
          },
          "Open in Table"
        ),
        el(
          "button",
          {
            type: "button",
            class: "btn btn-ghost btn-sm",
            title: "Rename or merge this tag across all issues",
            onClick: () => renameTagPrompt(singleTag),
          },
          "Rename"
        ),
        el(
          "button",
          {
            type: "button",
            class: "btn btn-danger btn-sm",
            title: "Remove this tag from all issues",
            onClick: () => deleteTagPrompt(singleTag, matchingIssues.length),
          },
          "Delete"
        )
      );
    }

    const issueSearchInput = el("input", {
      type: "search",
      class: "filter-input",
      placeholder: "Filter issues…",
      "aria-label": "Filter issues in tag",
      value: state.tagIssueSearch,
      onInput: (e) => {
        state.tagIssueSearch = e.target.value;
        const pos = e.target.selectionStart;
        renderTagsView();
        const next = tagsView.querySelector(".tags-detail input[type='search']");
        if (next) {
          next.focus();
          if (pos !== null) next.setSelectionRange(pos, pos);
        }
      },
    });

    // Quick add-tag-to-issue picker for single tag view
    let quickAddPicker = null;
    if (singleTag) {
      const candidates = state.allProjectIssues.filter((i) => !(i.tags || []).includes(singleTag));
      if (candidates.length > 0) {
        const sel = el(
          "select",
          {
            class: "filter-input",
            "aria-label": `Add tag ${singleTag} to an issue`,
            onChange: async (e) => {
              const issueId = e.target.value;
              if (!issueId) return;
              try {
                await apiFetch(`/issues/${encodeURIComponent(issueId)}`, {
                  method: "PATCH",
                  body: { add_tags: [singleTag] },
                });
                await loadIssues();
              } catch (err) {
                showBanner(`Failed to tag ${issueId}: ${err.message}`);
              }
            },
          },
          el("option", { value: "" }, `+ Tag an issue…`),
          ...candidates.slice(0, 60).map((i) =>
            el("option", { value: i.id }, `${i.id} — ${i.title.slice(0, 48)}`)
          )
        );
        quickAddPicker = sel;
      }
    }

    const issueRows = visibleIssues.map((issue) => {
      const otherTags = (issue.tags || []).filter((t) => !activeTags.includes(t));
      return el(
        "div",
        {
          class: "tag-issue-row",
          "data-issue-id": issue.id,
          onClick: () => openIssueDetail(issue.id),
        },
        el(
          "div",
          { class: "tag-issue-main" },
          el("span", { class: `prio-pill p-${issue.priority}` }, `P${issue.priority}`),
          statusDotEl(issue.state),
          el("span", { class: "issue-id" }, issue.id),
          typePillEl(issue.issue_type),
          el("span", { class: "tag-issue-title" }, issue.title)
        ),
        el(
          "div",
          { class: "tag-issue-right" },
          ...otherTags.slice(0, 3).map((t) =>
            tagPillEl(t, {
              clickable: true,
              title: `Intersect with tag ${t}`,
              onClick: (e) => {
                e.stopPropagation();
                if (!state.selectedTags.includes(t)) {
                  state.selectedTags = isUntagged ? [t] : [...state.selectedTags, t];
                  renderTagsView();
                }
              },
            })
          ),
          issue.assignee ? avatarEl(issue.assignee) : null,
          el("span", { class: "muted", style: "font-size:11.5px;min-width:48px;text-align:right;" }, formatRelTime(issue.updated_at)),
          singleTag
            ? el(
                "button",
                {
                  type: "button",
                  class: "meta-del-btn",
                  title: `Remove "${singleTag}" from ${issue.id}`,
                  onClick: async (e) => {
                    e.stopPropagation();
                    try {
                      await apiFetch(`/issues/${encodeURIComponent(issue.id)}`, {
                        method: "PATCH",
                        body: { remove_tags: [singleTag] },
                      });
                      await loadIssues();
                    } catch (err) {
                      showBanner(`Failed to untag ${issue.id}: ${err.message}`);
                    }
                  },
                },
                "×"
              )
            : null
        )
      );
    });

    const detailPane = el(
      "div",
      { class: "tags-detail" },
      el(
        "div",
        { class: "tag-detail-header" },
        el(
          "div",
          { class: "tag-detail-title-group" },
          el("div", { class: "tag-selected-pills" }, ...selectedChips),
          el(
            "span",
            { class: "muted", style: "font-size:12.5px;" },
            `${matchingIssues.length} ${matchingIssues.length === 1 ? "issue" : "issues"} · ${activeCount} active · ${doneCount} done`
          )
        ),
        el("div", { class: "tag-detail-actions" }, ...actionButtons)
      ),
      relatedTags.length > 0
        ? el(
            "div",
            { class: "tag-related-bar" },
            el("span", { class: "muted" }, "Combine with:"),
            ...relatedTags.map(([rt, cnt]) =>
              tagPillEl(rt, {
                clickable: true,
                prefix: "+ ",
                suffix: ` (${cnt})`,
                title: `Show issues tagged with both ${activeTags.join(" + ")} and ${rt}`,
                onClick: () => {
                  state.selectedTags = [...state.selectedTags, rt];
                  renderTagsView();
                },
              })
            )
          )
        : null,
      el(
        "div",
        { class: "tag-detail-subbar" },
        el(
          "div",
          { class: "seg-group", role: "group", "aria-label": "Filter by status" },
          ...[
            ["all", `All (${matchingIssues.length})`],
            ["active", `Active (${activeCount})`],
            ["done", `Done (${doneCount})`],
          ].map(([k, lbl]) =>
            el(
              "button",
              {
                type: "button",
                class: `seg-btn${state.tagStatusFilter === k ? " active" : ""}`,
                onClick: () => {
                  state.tagStatusFilter = k;
                  renderTagsView();
                },
              },
              lbl
            )
          )
        ),
        el("div", { class: "tags-controls" }, issueSearchInput, quickAddPicker)
      ),
      issueRows.length > 0
        ? el("div", { class: "tag-issues-list" }, ...issueRows)
        : el(
            "div",
            { class: "empty-state" },
            "No issues match this tag filter."
          )
    );

    tagsView.append(el("div", { class: "tags-split" }, tagSidebar, detailPane));
  }

  // ==================== Graph View ====================
  function svgEl(tag, attrs = {}, text = null) {
    const node = document.createElementNS("http://www.w3.org/2000/svg", tag);
    for (const [k, v] of Object.entries(attrs)) {
      if (v !== null && v !== undefined) node.setAttribute(k, String(v));
    }
    if (text !== null) node.textContent = text;
    return node;
  }

  function renderGraph() {
    graphCanvas.innerHTML = "";
    const graph = state.graph;
    if (!graph || !graph.issues || graph.issues.length === 0) {
      graphCanvas.append(el("p", { class: "muted", style: "padding:24px;" }, "No issues to visualize."));
      return;
    }

    const visibleIds = new Set(state.issues.map((i) => i.id));
    const issues = graph.issues.filter((i) => visibleIds.size === 0 || visibleIds.has(i.id));
    const idSet = new Set(issues.map((i) => i.id));
    const relations = (graph.relations || []).filter(
      (r) => idSet.has(r.from_issue_id) && idSet.has(r.to_issue_id)
    );

    const incoming = Object.fromEntries(issues.map((i) => [i.id, []]));
    for (const r of relations) {
      if (r.relation_type === "parent" || r.relation_type === "blocked_by") {
        incoming[r.from_issue_id].push(r.to_issue_id);
      }
    }

    const depth = {};
    function getDepth(id, stack = new Set()) {
      if (depth[id] !== undefined) return depth[id];
      if (stack.has(id)) return 0;
      stack.add(id);
      let d = 0;
      for (const p of incoming[id] || []) d = Math.max(d, getDepth(p, stack) + 1);
      stack.delete(id);
      depth[id] = d;
      return d;
    }

    const layers = new Map();
    for (const issue of issues) {
      const d = getDepth(issue.id);
      if (!layers.has(d)) layers.set(d, []);
      layers.get(d).push(issue);
    }

    const nodeW = 228;
    const nodeH = 64;
    const colGap = 76;
    const rowGap = 20;
    const pad = 28;

    const sortedCols = [...layers.keys()].sort((a, b) => a - b);
    const positions = {};
    let maxRows = 1;
    sortedCols.forEach((col, colIdx) => {
      const list = layers.get(col);
      maxRows = Math.max(maxRows, list.length);
      list.forEach((issue, rowIdx) => {
        positions[issue.id] = {
          x: pad + colIdx * (nodeW + colGap),
          y: pad + rowIdx * (nodeH + rowGap),
        };
      });
    });

    const width = Math.max(640, pad * 2 + sortedCols.length * nodeW + Math.max(0, sortedCols.length - 1) * colGap);
    const height = Math.max(320, pad * 2 + maxRows * nodeH + Math.max(0, maxRows - 1) * rowGap);

    const svg = svgEl("svg", { width, height, viewBox: `0 0 ${width} ${height}` });
    const isDark = document.documentElement.dataset.theme === "dark";
    const parentColor = isDark ? "#f4f4f5" : "#18181b";
    const defs = svgEl("defs");
    for (const [id, color] of [
      ["arrow-parent", parentColor],
      ["arrow-blocked", isDark ? "#f59e0b" : "#d97706"],
      ["arrow-discovered", isDark ? "#a78bfa" : "#7c3aed"],
      ["arrow-relates", isDark ? "#71717a" : "#a1a1aa"],
    ]) {
      const marker = svgEl("marker", {
        id,
        viewBox: "0 0 10 10",
        refX: 9,
        refY: 5,
        markerWidth: 6,
        markerHeight: 6,
        orient: "auto-start-reverse",
      });
      marker.append(svgEl("path", { d: "M 0 1 L 10 5 L 0 9 z", fill: color }));
      defs.append(marker);
    }
    svg.append(defs);

    for (const r of relations) {
      const isDir = r.relation_type === "parent" || r.relation_type === "blocked_by" || r.relation_type === "discovered_from";
      const src = positions[isDir ? r.to_issue_id : r.from_issue_id];
      const dst = positions[isDir ? r.from_issue_id : r.to_issue_id];
      if (!src || !dst) continue;

      const x1 = src.x + nodeW;
      const y1 = src.y + nodeH / 2;
      const x2 = dst.x;
      const y2 = dst.y + nodeH / 2;
      const cx = (x1 + x2) / 2;
      const d = `M ${x1} ${y1} C ${cx} ${y1}, ${cx} ${y2}, ${x2} ${y2}`;

      let stroke = "#a1a1aa";
      let dash = "3 4";
      let markerEnd = "url(#arrow-relates)";
      if (r.relation_type === "parent") {
        stroke = parentColor;
        dash = "6 4";
        markerEnd = "url(#arrow-parent)";
      } else if (r.relation_type === "blocked_by") {
        stroke = isDark ? "#f59e0b" : "#d97706";
        dash = null;
        markerEnd = "url(#arrow-blocked)";
      } else if (r.relation_type === "discovered_from") {
        stroke = isDark ? "#a78bfa" : "#7c3aed";
        dash = "4 3";
        markerEnd = "url(#arrow-discovered)";
      }

      svg.append(
        svgEl("path", {
          d,
          fill: "none",
          stroke,
          "stroke-width": 1.6,
          "stroke-dasharray": dash,
          "marker-end": markerEnd,
        })
      );
    }

    const stateColors = {
      open: "#52525b",
      processing: "#d97706",
      review: "#7c3aed",
      blocked: "#dc2626",
      deferred: "#a1a1aa",
      done: "#16a34a",
      closed: "#71717a",
      cancelled: "#a1a1aa",
    };

    for (const issue of issues) {
      const pos = positions[issue.id];
      const g = svgEl("g", { class: "graph-node", transform: `translate(${pos.x}, ${pos.y})` });
      g.addEventListener("click", () => openIssueDetail(issue.id));

      g.append(svgEl("rect", { class: "node-box", width: nodeW, height: nodeH }));
      g.append(
        svgEl("rect", {
          x: 0,
          y: 0,
          width: 4,
          height: nodeH,
          fill: stateColors[issue.state] || "#52525b",
          rx: 2,
        })
      );
      g.append(svgEl("text", { x: 12, y: 21, class: "g-id" }, issue.id));
      g.append(
        svgEl(
          "text",
          { x: nodeW - 10, y: 21, class: "g-meta", "text-anchor": "end" },
          `P${issue.priority} · ${STATE_LABELS[issue.state] || issue.state}`
        )
      );
      const shortTitle = issue.title.length > 29 ? `${issue.title.slice(0, 28)}…` : issue.title;
      g.append(svgEl("text", { x: 12, y: 44, class: "g-title" }, shortTitle));
      svg.append(g);
    }

    graphCanvas.append(svg);
  }

  // ==================== Activity View (like screenshot 3) ====================
  function renderActivityView() {
    activityFeed.innerHTML = "";
    const sorted = [...state.issues].sort(
      (a, b) => new Date(b.updated_at).getTime() - new Date(a.updated_at).getTime()
    );
    if (sorted.length === 0) {
      activityFeed.append(el("p", { class: "muted" }, "No activity recorded yet."));
      return;
    }
    for (const issue of sorted) {
      const actor = issue.assignee || issue.created_by || "system";
      const verb = issue.closed_at
        ? `marked ${STATE_LABELS[issue.state] || issue.state}`
        : `updated (${STATE_LABELS[issue.state] || issue.state})`;
      activityFeed.append(
        el(
          "div",
          { class: "activity-row", onClick: () => openIssueDetail(issue.id) },
          el(
            "div",
            { class: "activity-row-left" },
            avatarEl(actor),
            el(
              "div",
              { class: "activity-text" },
              el("div", { class: "activity-headline" }, el("strong", {}, actor), ` ${verb}`),
              el(
                "div",
                { class: "activity-sub" },
                statusDotEl(issue.state),
                el("span", { class: "issue-id" }, issue.id),
                el("span", {}, issue.title)
              )
            )
          ),
          el("span", { class: "activity-time", title: formatDateTime(issue.updated_at) }, formatRelTime(issue.updated_at))
        )
      );
    }
  }

  // ==================== Full-Page Issue Detail (like screenshot 1) ====================
  async function openIssueDetail(issueId) {
    state.selectedIssueId = issueId;
    state.selectedIssueDetail = null;
    renderSidebarProjects();
    updateSidebarCounts();
    render();
    detailView.innerHTML = "";
    detailView.append(el("div", { class: "detail-doc" }, el("p", { class: "muted" }, "Loading issue…")));

    try {
      const detail = await apiFetch(`/issues/${encodeURIComponent(issueId)}`);
      state.selectedIssueDetail = detail;
      renderIssueDetailPage(detail);
      renderInspector();
    } catch (err) {
      detailView.innerHTML = "";
      detailView.append(
        el("div", { class: "detail-doc" }, el("p", { class: "error-text" }, `Failed to load issue: ${err.message}`))
      );
    }
  }

  function closeIssueDetail() {
    state.selectedIssueId = null;
    state.selectedIssueDetail = null;
    renderSidebarProjects();
    updateSidebarCounts();
    render();
  }

  async function patchSelectedIssue(body) {
    if (!state.selectedIssueId) return;
    try {
      const updated = await apiFetch(`/issues/${encodeURIComponent(state.selectedIssueId)}`, {
        method: "PATCH",
        body,
      });
      state.selectedIssueDetail = updated;
      renderIssueDetailPage(updated);
      await loadIssues();
    } catch (err) {
      showBanner(`Failed to update issue: ${err.message}`);
    }
  }

  function formatBytes(bytes) {
    const n = Number(bytes) || 0;
    if (n >= 1024 * 1024 * 1024) return `${(n / (1024 * 1024 * 1024)).toFixed(1)} GiB`;
    if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(1)} MiB`;
    if (n >= 1024) return `${(n / 1024).toFixed(1)} KiB`;
    return `${n} B`;
  }

  function isPreviewableImage(contentType) {
    const base = String(contentType || "").split(";")[0].trim().toLowerCase();
    return base === "image/png" || base === "image/jpeg" || base === "image/gif" || base === "image/webp";
  }

  function attachmentExtBadge(filename) {
    const parts = String(filename || "").split(".");
    if (parts.length < 2) return "FILE";
    return parts.pop().slice(0, 4).toUpperCase() || "FILE";
  }

  async function fetchAttachmentBlob(issueId, attachmentId, inline = false) {
    if (!state.token) {
      openAuthModal("Please enter your API token to continue.");
      throw new Error("Missing API token");
    }
    const qs = inline ? "?inline=true" : "";
    const resp = await fetch(
      `/api/v1/issues/${encodeURIComponent(issueId)}/attachments/${encodeURIComponent(attachmentId)}${qs}`,
      {
        headers: { Authorization: `Bearer ${state.token}` },
      }
    );
    if (resp.status === 401) {
      openAuthModal("Invalid or expired API token (401 Unauthorized).");
      throw new Error("Unauthorized");
    }
    if (!resp.ok) {
      const text = await resp.text();
      throw new Error(`HTTP ${resp.status}: ${text}`);
    }
    return resp.blob();
  }

  async function downloadAttachmentFile(issueId, att) {
    try {
      const blob = await fetchAttachmentBlob(issueId, att.id, false);
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = att.filename || att.id;
      document.body.appendChild(a);
      a.click();
      a.remove();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
    } catch (err) {
      showBanner(`Failed to download ${att.filename}: ${err.message}`);
    }
  }

  async function openAttachmentPreview(issueId, att) {
    try {
      const blob = await fetchAttachmentBlob(issueId, att.id, true);
      const url = URL.createObjectURL(blob);
      const dlg = el(
        "dialog",
        { class: "modal attachment-preview-dialog" },
        el(
          "div",
          { class: "modal-header" },
          el(
            "div",
            { class: "attachment-preview-title" },
            el("strong", {}, att.filename),
            el("span", { class: "muted", style: "font-size:12px;" }, `${formatBytes(att.size_bytes)} · ${att.content_type}`)
          ),
          el(
            "div",
            { style: "display:flex;gap:6px;align-items:center;" },
            el(
              "button",
              {
                type: "button",
                class: "btn btn-ghost btn-sm",
                onClick: () => downloadAttachmentFile(issueId, att),
              },
              "Download"
            ),
            el(
              "button",
              {
                type: "button",
                class: "icon-btn",
                title: "Close preview",
                onClick: () => dlg.close(),
              },
              "✕"
            )
          )
        ),
        el(
          "div",
          { class: "attachment-preview-body" },
          el("img", { src: url, alt: att.filename })
        )
      );
      dlg.addEventListener("close", () => {
        URL.revokeObjectURL(url);
        dlg.remove();
      });
      dlg.addEventListener("click", (e) => {
        if (e.target === dlg) dlg.close();
      });
      document.body.appendChild(dlg);
      dlg.showModal();
    } catch (err) {
      showBanner(`Failed to preview ${att.filename}: ${err.message}`);
    }
  }

  async function uploadAttachmentFiles(issueId, fileList, statusEl) {
    const files = Array.from(fileList || []);
    if (files.length === 0) return;
    const uploader = getAuthor() || "web-user";
    let uploaded = 0;
    try {
      for (const file of files) {
        if (statusEl) {
          statusEl.textContent = `Uploading ${file.name} (${uploaded + 1}/${files.length})…`;
        }
        const form = new FormData();
        form.append("uploaded_by", uploader);
        form.append("file", file, file.name);
        await apiFetch(`/issues/${encodeURIComponent(issueId)}/attachments`, {
          method: "POST",
          body: form,
        });
        uploaded += 1;
      }
      await openIssueDetail(issueId);
    } catch (err) {
      showBanner(`Failed to upload attachment: ${err.message}`);
      if (statusEl) statusEl.textContent = "";
      if (uploaded > 0) {
        await openIssueDetail(issueId);
      }
    }
  }

  function renderIssueDetailPage(detail) {
    const issue = detail.issue || detail;
    const relations = detail.relations || [];
    const logs = detail.logs || [];
    const commits = detail.commits || [];
    const sessions = detail.sessions || [];
    const attachments = detail.attachments || [];

    detailView.innerHTML = "";
    const doc = el("div", { class: "detail-doc" });

    // Edit form (toggled via Edit button)
    const editPanel = el("form", { class: "edit-panel hidden" });
    const editTitle = el("input", { type: "text", value: issue.title, required: "true" });
    const editDesc = el("textarea", { rows: "7" }, issue.description || "");
    const editErr = el("p", { class: "error-text hidden" });
    editPanel.append(
      el("label", { class: "field" }, el("span", {}, "Title"), editTitle),
      el("label", { class: "field" }, el("span", {}, "Description (Markdown)"), editDesc),
      editErr,
      el(
        "div",
        { class: "modal-actions" },
        el("button", { type: "button", class: "btn btn-ghost btn-sm", onClick: () => editPanel.classList.add("hidden") }, "Cancel"),
        el("button", { type: "submit", class: "btn btn-primary btn-sm" }, "Save")
      )
    );
    editPanel.addEventListener("submit", async (e) => {
      e.preventDefault();
      editErr.classList.add("hidden");
      try {
        await patchSelectedIssue({
          title: editTitle.value.trim(),
          description: editDesc.value.trim() ? editDesc.value : null,
        });
      } catch (err) {
        editErr.textContent = err.message;
        editErr.classList.remove("hidden");
      }
    });

    // Title row
    doc.append(
      el(
        "div",
        { class: "detail-title-row" },
        el("h1", { class: "detail-title" }, issue.title),
        el(
          "button",
          {
            type: "button",
            class: "btn btn-ghost btn-sm",
            onClick: () => editPanel.classList.toggle("hidden"),
          },
          "Edit"
        )
      )
    );

    // Parent / Discovered-from banner (like screenshot 1 "Sub-issue of TGS-3")
    const parentRel = relations.find((r) => r.from_issue_id === issue.id && r.relation_type === "parent");
    const discRel = relations.find((r) => r.from_issue_id === issue.id && r.relation_type === "discovered_from");
    if (parentRel || discRel || issue.discovered_from_session) {
      const chips = [];
      if (parentRel) {
        const target = state.allProjectIssues.find((i) => i.id === parentRel.to_issue_id);
        chips.push(
          el("span", {}, "Sub-issue of"),
          el(
            "button",
            { type: "button", class: "link-chip", onClick: () => openIssueDetail(parentRel.to_issue_id) },
            target ? statusDotEl(target.state) : null,
            el("span", { class: "issue-id" }, parentRel.to_issue_id),
            target ? el("span", {}, target.title.slice(0, 60)) : null
          )
        );
      }
      if (discRel) {
        const target = state.allProjectIssues.find((i) => i.id === discRel.to_issue_id);
        chips.push(
          el("span", {}, "Discovered from"),
          el(
            "button",
            { type: "button", class: "link-chip", onClick: () => openIssueDetail(discRel.to_issue_id) },
            target ? statusDotEl(target.state) : null,
            el("span", { class: "issue-id" }, discRel.to_issue_id)
          )
        );
      }
      if (issue.discovered_from_session) {
        chips.push(
          el("span", { class: "pill", title: "Discovered in agent session" }, `session: ${issue.discovered_from_session}`)
        );
      }
      doc.append(el("div", { class: "detail-sub-banner" }, ...chips));
    }

    doc.append(editPanel);

    // Description
    const bodyBox = el("div", { class: "detail-body" });
    if (issue.description && issue.description.trim()) {
      bodyBox.append(renderMarkdown(issue.description));
    } else {
      bodyBox.append(el("p", { class: "muted" }, "No description provided."));
    }
    doc.append(bodyBox);

    // Sub-issues & Relations section
    const relTypeSel = el(
      "select",
      { "aria-label": "Relation type" },
      ...RELATION_TYPES.map((t) => el("option", { value: t }, t.replace("_", " ")))
    );
    const relTargetInp = el("input", { type: "text", placeholder: "Target issue ID", required: "true" });
    const relForm = el(
      "form",
      {
        class: "inline-form hidden",
        onSubmit: async (e) => {
          e.preventDefault();
          const target_id = relTargetInp.value.trim();
          if (!target_id) return;
          try {
            const updated = await apiFetch(`/issues/${encodeURIComponent(issue.id)}/relations`, {
              method: "POST",
              body: { relation_type: relTypeSel.value, target_id },
            });
            state.selectedIssueDetail = updated;
            renderIssueDetailPage(updated);
            await loadIssues();
          } catch (err) {
            showBanner(`Failed to link relation: ${err.message}`);
          }
        },
      },
      relTypeSel,
      relTargetInp,
      el("button", { type: "submit", class: "btn btn-primary btn-sm" }, "Link")
    );

    doc.append(
      el(
        "section",
        { class: "detail-section" },
        el(
          "div",
          { class: "detail-section-header" },
          el("h3", {}, `Relations & Sub-issues (${relations.length})`),
          el(
            "button",
            {
              type: "button",
              class: "btn btn-ghost btn-sm",
              onClick: () => {
                relForm.classList.toggle("hidden");
                if (!relForm.classList.contains("hidden")) relTargetInp.focus();
              },
            },
            "+ Add relation"
          )
        ),
        relations.length > 0
          ? el(
              "div",
              { class: "rel-list" },
              ...relations.map((r) => {
                const isOut = r.from_issue_id === issue.id;
                const otherId = isOut ? r.to_issue_id : r.from_issue_id;
                const otherIssue = state.allProjectIssues.find((i) => i.id === otherId);
                return el(
                  "div",
                  { class: "rel-item" },
                  el(
                    "div",
                    { class: "rel-item-main" },
                    otherIssue ? statusDotEl(otherIssue.state) : null,
                    el("span", { class: "pill" }, isOut ? r.relation_type : `${r.relation_type} (incoming)`),
                    el("button", { type: "button", class: "link-btn", onClick: () => openIssueDetail(otherId) }, otherId),
                    otherIssue ? el("span", { class: "muted", style: "overflow:hidden;text-overflow:ellipsis;white-space:nowrap;" }, otherIssue.title) : null
                  ),
                  isOut
                    ? el(
                        "button",
                        {
                          type: "button",
                          class: "meta-del-btn",
                          title: "Remove relation",
                          onClick: async () => {
                            try {
                              const updated = await apiFetch(
                                `/issues/${encodeURIComponent(issue.id)}/relations`,
                                {
                                  method: "DELETE",
                                  body: { relation_type: r.relation_type, target_id: r.to_issue_id },
                                }
                              );
                              state.selectedIssueDetail = updated;
                              renderIssueDetailPage(updated);
                              await loadIssues();
                            } catch (err) {
                              showBanner(`Failed to unlink: ${err.message}`);
                            }
                          },
                        },
                        "×"
                      )
                    : null
                );
              })
            )
          : el("p", { class: "muted", style: "margin:0;font-size:12.5px;" }, "No linked issues."),
        relForm
      )
    );

    // Attachments section
    const fileInput = el("input", { type: "file", multiple: "true", class: "hidden" });
    const uploadStatus = el("span", { class: "muted attachment-upload-status" });
    fileInput.addEventListener("change", async () => {
      if (fileInput.files && fileInput.files.length > 0) {
        await uploadAttachmentFiles(issue.id, fileInput.files, uploadStatus);
        fileInput.value = "";
      }
    });

    const dropzone = el(
      "div",
      {
        class: "attachments-dropzone",
        tabindex: "0",
        role: "button",
        "aria-label": "Upload attachments by clicking, dropping files, or pasting an image",
      },
      el("span", {}, "Drop files here, paste an image, or "),
      el(
        "button",
        {
          type: "button",
          class: "btn btn-ghost btn-sm",
          onClick: (e) => {
            e.stopPropagation();
            fileInput.click();
          },
        },
        "Choose files"
      ),
      uploadStatus,
      fileInput
    );

    dropzone.addEventListener("click", (e) => {
      if (e.target === dropzone) fileInput.click();
    });
    dropzone.addEventListener("keydown", (e) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        fileInput.click();
      }
    });
    dropzone.addEventListener("dragover", (e) => {
      e.preventDefault();
      dropzone.classList.add("drag-over");
    });
    dropzone.addEventListener("dragleave", () => {
      dropzone.classList.remove("drag-over");
    });
    dropzone.addEventListener("drop", async (e) => {
      e.preventDefault();
      dropzone.classList.remove("drag-over");
      if (e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files.length > 0) {
        await uploadAttachmentFiles(issue.id, e.dataTransfer.files, uploadStatus);
      }
    });
    dropzone.addEventListener("paste", async (e) => {
      const files = e.clipboardData && e.clipboardData.files;
      if (files && files.length > 0) {
        e.preventDefault();
        await uploadAttachmentFiles(issue.id, files, uploadStatus);
      }
    });

    const attachmentCards = attachments.map((att) => {
      const canPreview = isPreviewableImage(att.content_type);
      const previewEl = canPreview
        ? el("div", { class: "attachment-thumb", title: `Preview ${att.filename}` }, el("span", { class: "attachment-badge" }, "IMG"))
        : el("div", { class: "attachment-thumb" }, el("span", { class: "attachment-badge" }, attachmentExtBadge(att.filename)));

      if (canPreview) {
        previewEl.classList.add("clickable");
        previewEl.addEventListener("click", () => openAttachmentPreview(issue.id, att));
        fetchAttachmentBlob(issue.id, att.id, true)
          .then((blob) => {
            const url = URL.createObjectURL(blob);
            const img = el("img", { src: url, alt: att.filename });
            img.addEventListener("load", () => {
              // Keep URL alive while rendered; browser releases on page unload
            });
            previewEl.innerHTML = "";
            previewEl.append(img);
          })
          .catch(() => {
            // Keep fallback IMG badge on error
          });
      }

      return el(
        "div",
        { class: "attachment-card" },
        previewEl,
        el(
          "div",
          { class: "attachment-info" },
          el("div", { class: "attachment-name", title: att.filename }, att.filename),
          el(
            "div",
            { class: "attachment-meta muted" },
            `${formatBytes(att.size_bytes)} · ${att.uploaded_by} · ${formatRelTime(att.created_at)}`
          )
        ),
        el(
          "div",
          { class: "attachment-actions" },
          canPreview
            ? el(
                "button",
                {
                  type: "button",
                  class: "btn btn-ghost btn-sm",
                  onClick: () => openAttachmentPreview(issue.id, att),
                },
                "Preview"
              )
            : null,
          el(
            "button",
            {
              type: "button",
              class: "btn btn-ghost btn-sm",
              onClick: () => downloadAttachmentFile(issue.id, att),
            },
            "Download"
          ),
          el(
            "button",
            {
              type: "button",
              class: "btn btn-ghost btn-sm",
              title: `Delete ${att.filename}`,
              onClick: async () => {
                if (!confirm(`Delete attachment "${att.filename}"?`)) return;
                try {
                  await apiFetch(
                    `/issues/${encodeURIComponent(issue.id)}/attachments/${encodeURIComponent(att.id)}`,
                    { method: "DELETE" }
                  );
                  await openIssueDetail(issue.id);
                } catch (err) {
                  showBanner(`Failed to delete attachment: ${err.message}`);
                }
              },
            },
            "✕"
          )
        )
      );
    });

    doc.append(
      el(
        "section",
        { class: "detail-section" },
        el("h3", {}, `Attachments (${attachments.length})`),
        attachments.length > 0 ? el("div", { class: "attachments-list" }, ...attachmentCards) : null,
        dropzone
      )
    );

    // Agent Sessions & Git Commits (only when present)
    if (sessions.length > 0 || commits.length > 0) {
      const items = [];
      for (const s of sessions) {
        items.push(
          el(
            "div",
            { class: "timeline-item" },
            avatarEl(s.author),
            el(
              "div",
              { class: "timeline-body" },
              el(
                "div",
                { class: "timeline-meta" },
                el("strong", {}, s.author),
                el("span", { class: "pill" }, `session ${s.session_id}`),
                el("span", { class: "pill" }, s.machine_name),
                el("span", {}, formatRelTime(s.created_at))
              ),
              s.summary
                ? el(
                    "details",
                    { class: "session-summary", open: true },
                    el("summary", {}, "Session summary"),
                    el("pre", {}, s.summary)
                  )
                : null
            )
          )
        );
      }
      for (const c of commits) {
        items.push(
          el(
            "div",
            { class: "timeline-item" },
            el("span", { class: "avatar-mini" }, "⌥"),
            el(
              "div",
              { class: "timeline-body" },
              el(
                "div",
                { class: "timeline-meta" },
                el("code", { title: c.sha }, c.sha.slice(0, 10)),
                c.branch ? el("span", { class: "pill" }, c.branch) : null,
                el("span", {}, formatRelTime(c.created_at))
              ),
              c.message ? el("div", { class: "timeline-msg" }, c.message) : null
            )
          )
        );
      }
      doc.append(
        el(
          "section",
          { class: "detail-section" },
          el("h3", {}, `Sessions & Commits (${sessions.length + commits.length})`),
          el("div", { class: "timeline-list" }, ...items)
        )
      );
    }

    // Activity & Session Logs + Composer (like screenshot 1)
    const logTextarea = el("textarea", { placeholder: "Leave a note or progress log…", required: "true" });
    const composer = el(
      "form",
      {
        class: "composer",
        onSubmit: async (e) => {
          e.preventDefault();
          const msg = logTextarea.value.trim();
          if (!msg) return;
          const author = getAuthor() || "web-user";
          try {
            await apiFetch(`/issues/${encodeURIComponent(issue.id)}/logs`, {
              method: "POST",
              body: { author, message: msg },
            });
            await openIssueDetail(issue.id);
          } catch (err) {
            showBanner(`Failed to add note: ${err.message}`);
          }
        },
      },
      logTextarea,
      el(
        "div",
        { class: "composer-actions" },
        el("span", { class: "muted", style: "font-size:11.5px;" }, `Posting as ${localStorage.getItem(STORAGE_AUTHOR) || "web-user"}`),
        el("button", { type: "submit", class: "btn btn-primary btn-sm" }, "Post ↑")
      )
    );

    const activityItems = [
      el(
        "div",
        { class: "timeline-item", style: "border-color:transparent;background:transparent;padding:4px 2px;" },
        avatarEl(issue.created_by || "system"),
        el(
          "div",
          { class: "timeline-body" },
          el(
            "div",
            { class: "timeline-meta", style: "margin:0;justify-content:space-between;" },
            el("span", {}, el("strong", {}, issue.created_by || "system"), " created this issue"),
            el("span", { title: formatDateTime(issue.created_at) }, formatRelTime(issue.created_at))
          )
        )
      ),
      ...logs.map((l) =>
        el(
          "div",
          { class: "timeline-item" },
          avatarEl(l.author),
          el(
            "div",
            { class: "timeline-body" },
            el(
              "div",
              { class: "timeline-meta" },
              el("strong", {}, l.author),
              el("span", { title: formatDateTime(l.created_at) }, formatRelTime(l.created_at))
            ),
            el("div", { class: "timeline-msg" }, l.message)
          )
        )
      ),
    ];

    doc.append(
      el(
        "section",
        { class: "detail-section" },
        el("h3", {}, "Activity"),
        el("div", { class: "timeline-list" }, ...activityItems),
        composer
      )
    );

    detailView.append(doc);
  }

  // ==================== Right Properties Inspector ====================
  function renderInspector() {
    inspector.classList.toggle("collapsed", !state.inspectorOpen);
    btnToggleInspector.setAttribute("aria-pressed", String(state.inspectorOpen));
    inspectorContent.innerHTML = "";

    if (state.selectedIssueDetail) {
      renderIssueInspector(state.selectedIssueDetail);
    } else {
      renderProjectInspector();
    }
  }

  function renderProjectInspector() {
    const proj = currentProject();
    if (!proj) {
      inspectorContent.append(el("p", { class: "muted" }, "Select a project to inspect properties."));
      return;
    }

    const counts = Object.fromEntries(STATES.map((s) => [s, 0]));
    const typeCounts = new Map();
    for (const i of state.allProjectIssues) {
      if (counts[i.state] !== undefined) counts[i.state]++;
      const t = String(i.issue_type || "task");
      typeCounts.set(t, (typeCounts.get(t) || 0) + 1);
    }
    const sortedTypes = [...typeCounts.entries()].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
    const { tags: projectTags } = computeTagStats(state.allProjectIssues);
    const topTags = [...projectTags].sort((a, b) => b.total - a.total || a.tag.localeCompare(b.tag)).slice(0, 10);

    inspectorContent.append(
      el(
        "div",
        { class: "inspector-section" },
        el("div", { class: "inspector-header" }, "Properties"),
        el(
          "div",
          { class: "prop-list" },
          el("div", { class: "prop-row" }, el("span", { class: "prop-label" }, "Project"), el("span", { class: "prop-value" }, proj.name || proj.id)),
          el("div", { class: "prop-row" }, el("span", { class: "prop-label" }, "Slug"), el("span", { class: "prop-value" }, el("code", {}, proj.id))),
          el("div", { class: "prop-row" }, el("span", { class: "prop-label" }, "Prefix"), el("span", { class: "prop-value" }, el("code", {}, proj.prefix))),
          el("div", { class: "prop-row" }, el("span", { class: "prop-label" }, "Issues"), el("span", { class: "prop-value" }, String(state.allProjectIssues.length))),
          proj.description
            ? el("p", { class: "muted", style: "margin:4px 0 0;font-size:12px;" }, proj.description)
            : null
        )
      ),
      el("div", { class: "prop-divider" }),
      el(
        "div",
        { class: "inspector-section" },
        el("div", { class: "inspector-header" }, "By status"),
        el(
          "div",
          { class: "prop-list" },
          ...STATES.filter((st) => counts[st] > 0 || ["open", "processing", "review", "deferred", "done"].includes(st)).map((st) =>
            el(
              "button",
              {
                type: "button",
                class: "prop-stat-row",
                onClick: () => applyQuickFilter("state", st),
              },
              el("span", { style: "display:inline-flex;align-items:center;gap:7px;" }, statusDotEl(st), STATE_LABELS[st]),
              el("span", { class: "nav-count" }, String(counts[st]))
            )
          )
        )
      ),
      sortedTypes.length > 0 ? el("div", { class: "prop-divider" }) : null,
      sortedTypes.length > 0
        ? el(
            "div",
            { class: "inspector-section" },
            el("div", { class: "inspector-header" }, "By type"),
            el(
              "div",
              { class: "prop-list" },
              ...sortedTypes.map(([t, cnt]) =>
                el(
                  "button",
                  {
                    type: "button",
                    class: "prop-stat-row",
                    onClick: () => applyQuickFilter("issue_type", t),
                  },
                  typePillEl(t),
                  el("span", { class: "nav-count" }, String(cnt))
                )
              )
            )
          )
        : null,
      el("div", { class: "prop-divider" }),
      el(
        "div",
        { class: "inspector-section" },
        el(
          "div",
          { class: "inspector-header" },
          el("span", {}, `Tags (${projectTags.length})`),
          el(
            "button",
            { type: "button", class: "btn btn-ghost btn-sm", onClick: () => openTagView(null) },
            "Browse all"
          )
        ),
        topTags.length > 0
          ? el(
              "div",
              { class: "prop-tags" },
              ...topTags.map((t) =>
                tagPillEl(t.tag, {
                  clickable: true,
                  suffix: ` ${t.total}`,
                  title: `Browse ${t.total} issues tagged "${t.tag}"`,
                  onClick: () => openTagView(t.tag),
                })
              )
            )
          : el("p", { class: "muted", style: "margin:0;font-size:12px;" }, "No tags yet.")
      ),
      el("div", { class: "prop-divider" }),
      el(
        "div",
        { class: "inspector-section" },
        el(
          "div",
          { class: "inspector-header" },
          el("span", {}, "Recent activity"),
          el(
            "button",
            { type: "button", class: "btn btn-ghost btn-sm", onClick: () => setView("activity") },
            "View all"
          )
        ),
        el(
          "div",
          { class: "inspector-activity" },
          ...[...state.allProjectIssues]
            .sort((a, b) => new Date(b.updated_at) - new Date(a.updated_at))
            .slice(0, 6)
            .map((i) => {
              const actor = i.assignee || i.created_by || "system";
              return el(
                "div",
                { class: "inspector-act-item", onClick: () => openIssueDetail(i.id) },
                avatarEl(actor),
                el(
                  "div",
                  { class: "inspector-act-text" },
                  el("div", {}, el("strong", {}, actor), ` · ${STATE_LABELS[i.state] || i.state}`),
                  el(
                    "div",
                    { style: "display:flex;align-items:center;gap:5px;margin-top:2px;" },
                    statusDotEl(i.state),
                    el("span", { style: "overflow:hidden;text-overflow:ellipsis;white-space:nowrap;" }, `${i.id} ${i.title}`)
                  ),
                  el("div", { class: "muted", style: "font-size:11px;margin-top:1px;" }, formatRelTime(i.updated_at))
                )
              );
            })
        )
      )
    );
  }

  function editablePropInput(value, placeholder, onSave) {
    const inp = el("input", {
      type: "text",
      class: "prop-input",
      value: value || "",
      placeholder,
    });
    const commit = () => {
      const next = inp.value.trim();
      const prev = (value || "").trim();
      if (next !== prev) onSave(next || null);
    };
    inp.addEventListener("blur", commit);
    inp.addEventListener("keydown", (e) => {
      if (e.key === "Enter") {
        e.preventDefault();
        inp.blur();
      }
    });
    return inp;
  }

  function renderIssueInspector(detail) {
    const issue = detail.issue || detail;

    const statusSelect = el(
      "select",
      {
        class: "prop-select",
        "aria-label": "Status",
        onChange: (e) => patchSelectedIssue({ state: e.target.value }),
      },
      ...STATES.map((s) => el("option", { value: s, selected: s === issue.state }, STATE_LABELS[s] || s))
    );

    const prioSelect = el(
      "select",
      {
        class: "prop-select",
        "aria-label": "Priority",
        onChange: (e) => patchSelectedIssue({ priority: Number(e.target.value) }),
      },
      ...PRIO_LABELS.map((lbl, idx) => el("option", { value: idx, selected: idx === issue.priority }, lbl))
    );

    const claimBtn = issue.assignee
      ? el(
          "button",
          {
            type: "button",
            class: "btn btn-ghost btn-sm",
            onClick: async () => {
              try {
                const updated = await apiFetch(`/issues/${encodeURIComponent(issue.id)}/unclaim`, {
                  method: "POST",
                  body: { reopen: true },
                });
                state.selectedIssueDetail = updated;
                renderIssueDetailPage(updated);
                await loadIssues();
              } catch (err) {
                showBanner(`Failed to unclaim: ${err.message}`);
              }
            },
          },
          "Unclaim"
        )
      : el(
          "button",
          {
            type: "button",
            class: "btn btn-primary btn-sm",
            onClick: async () => {
              const author = getAuthor();
              if (!author) return;
              try {
                const updated = await apiFetch(`/issues/${encodeURIComponent(issue.id)}/claim`, {
                  method: "POST",
                  body: { assignee: author },
                });
                state.selectedIssueDetail = updated;
                renderIssueDetailPage(updated);
                await loadIssues();
              } catch (err) {
                showBanner(`Failed to claim: ${err.message}`);
              }
            },
          },
          "Claim"
        );

    const extRefValue = el(
      "div",
      { class: "prop-value", style: "flex-direction:column;align-items:stretch;gap:2px;" },
      issue.external_ref && /^https?:\/\//i.test(issue.external_ref)
        ? el(
            "a",
            { class: "prop-link", href: issue.external_ref, target: "_blank", rel: "noopener noreferrer", style: "padding:2px 6px;" },
            issue.external_ref
          )
        : null,
      editablePropInput(issue.external_ref, "Add link or ref", (v) => patchSelectedIssue({ external_ref: v }))
    );

    const prValue = el(
      "div",
      { class: "prop-value", style: "flex-direction:column;align-items:stretch;gap:2px;" },
      renderPrPill(issue),
      editablePropInput(issue.pr_id, "PR ID (#42)", (v) => patchSelectedIssue({ pr_id: v }))
    );

    // Tags
    const tagInput = el("input", {
      type: "text",
      class: "prop-input",
      list: "project-tag-options",
      placeholder: "+ Add tag",
    });
    tagInput.addEventListener("keydown", (e) => {
      if (e.key === "Enter") {
        e.preventDefault();
        const t = tagInput.value.trim();
        if (t) patchSelectedIssue({ add_tags: [t] });
      }
    });

    const currentTags = new Set(issue.tags || []);
    const { tags: allProjTags } = computeTagStats(state.allProjectIssues);
    const suggestions = allProjTags
      .filter((t) => !currentTags.has(t.tag))
      .sort((a, b) => b.total - a.total || a.tag.localeCompare(b.tag))
      .slice(0, 6);

    const tagsSection = el(
      "div",
      { class: "inspector-section" },
      el("div", { class: "inspector-header" }, "Tags"),
      el(
        "div",
        { class: "prop-tags" },
        ...(issue.tags || []).map((t) =>
          el(
            "span",
            { class: `filter-chip pill-tag ${tagColorClass(t)}` },
            el(
              "button",
              {
                type: "button",
                class: "tag-chip-btn",
                title: `Browse issues tagged "${t}"`,
                onClick: () => openTagView(t),
              },
              el("span", { class: "color-dot" }),
              t
            ),
            el(
              "button",
              {
                type: "button",
                title: `Remove ${t}`,
                onClick: () => patchSelectedIssue({ remove_tags: [t] }),
              },
              "×"
            )
          )
        )
      ),
      tagInput,
      suggestions.length > 0
        ? el(
            "div",
            { class: "tag-suggestions", title: "Quick-add existing project tags" },
            ...suggestions.map((s) =>
              el(
                "button",
                {
                  type: "button",
                  class: `tag-suggest-btn ${tagColorClass(s.tag)}`,
                  onClick: () => patchSelectedIssue({ add_tags: [s.tag] }),
                },
                el("span", { class: "color-dot" }),
                `+ ${s.tag}`
              )
            )
          )
        : null
    );

    // Metadata
    const metaEntries = Object.entries(issue.metadata || {});
    const metaKey = el("input", { type: "text", placeholder: "key", style: "flex:1;min-width:0;" });
    const metaVal = el("input", { type: "text", placeholder: "value", style: "flex:1;min-width:0;" });
    const metaForm = el(
      "form",
      {
        class: "inline-form",
        onSubmit: async (e) => {
          e.preventDefault();
          const k = metaKey.value.trim();
          const v = metaVal.value.trim();
          if (!k) return;
          try {
            const updated = await apiFetch(`/issues/${encodeURIComponent(issue.id)}/meta`, {
              method: "PUT",
              body: { entries: { [k]: v } },
            });
            state.selectedIssueDetail = updated;
            renderInspector();
            await loadIssues();
          } catch (err) {
            showBanner(`Failed to set metadata: ${err.message}`);
          }
        },
      },
      metaKey,
      metaVal,
      el("button", { type: "submit", class: "btn btn-sm" }, "Set")
    );

    const metaSection = el(
      "div",
      { class: "inspector-section" },
      el("div", { class: "inspector-header" }, `Metadata (${metaEntries.length})`),
      metaEntries.length > 0
        ? el(
            "table",
            { class: "meta-table" },
            el(
              "tbody",
              {},
              ...metaEntries.map(([k, v]) =>
                el(
                  "tr",
                  {},
                  el("td", { class: "muted" }, k),
                  el("td", {}, v),
                  el(
                    "td",
                    { style: "width:22px;text-align:right;" },
                    el(
                      "button",
                      {
                        type: "button",
                        class: "meta-del-btn",
                        onClick: async () => {
                          try {
                            const updated = await apiFetch(
                              `/issues/${encodeURIComponent(issue.id)}/meta/${encodeURIComponent(k)}`,
                              { method: "DELETE" }
                            );
                            state.selectedIssueDetail = updated;
                            renderInspector();
                            await loadIssues();
                          } catch (err) {
                            showBanner(`Failed to remove metadata: ${err.message}`);
                          }
                        },
                      },
                      "×"
                    )
                  )
                )
              )
            )
          )
        : null,
      metaForm
    );

    inspectorContent.append(
      el(
        "div",
        { class: "inspector-section" },
        el(
          "div",
          { class: "inspector-header" },
          el("span", {}, "Properties"),
          el("div", { style: "display:flex;gap:4px;" }, claimBtn)
        ),
        el(
          "div",
          { class: "prop-list" },
          el("div", { class: "prop-row" }, el("span", { class: "prop-label" }, "Status"), el("span", { class: "prop-value" }, statusDotEl(issue.state), statusSelect)),
          el("div", { class: "prop-row" }, el("span", { class: "prop-label" }, "Priority"), el("span", { class: "prop-value" }, prioSelect)),
          el(
            "div",
            { class: "prop-row" },
            el("span", { class: "prop-label" }, "Type"),
            el(
              "span",
              { class: "prop-value" },
              el("span", { class: `color-dot ${typeColorClass(issue.issue_type)}` }),
              editablePropInput(issue.issue_type, "task", (v) => v && patchSelectedIssue({ issue_type: v }))
            )
          ),
          el("div", { class: "prop-row" }, el("span", { class: "prop-label" }, "Assignee"), el("span", { class: "prop-value" }, editablePropInput(issue.assignee, "Unassigned", (v) => patchSelectedIssue({ assignee: v })))),
          el("div", { class: "prop-row" }, el("span", { class: "prop-label" }, "Project"), el("span", { class: "prop-value" }, issue.project_id)),
          el("div", { class: "prop-row" }, el("span", { class: "prop-label" }, "Created by"), el("span", { class: "prop-value" }, editablePropInput(issue.created_by, "—", (v) => patchSelectedIssue({ created_by: v })))),
          el("div", { class: "prop-row" }, el("span", { class: "prop-label" }, "Source repo"), el("span", { class: "prop-value" }, editablePropInput(issue.source_repo, "—", (v) => patchSelectedIssue({ source_repo: v })))),
          el("div", { class: "prop-row" }, el("span", { class: "prop-label" }, "External ref"), extRefValue),
          el("div", { class: "prop-row" }, el("span", { class: "prop-label" }, "Discovered in"), el("span", { class: "prop-value" }, editablePropInput(issue.discovered_from_session, "Session ID", (v) => patchSelectedIssue({ discovered_from_session: v })))),
          el("div", { class: "prop-row" }, el("span", { class: "prop-label" }, "PR"), prValue)
        )
      ),
      el("div", { class: "prop-divider" }),
      tagsSection,
      el("div", { class: "prop-divider" }),
      metaSection,
      el("div", { class: "prop-divider" }),
      el(
        "div",
        { class: "prop-footer" },
        el("span", {}, `Created by ${issue.created_by || "unknown"} · ${formatShortDate(issue.created_at)}`),
        el("span", {}, `Updated ${formatRelTime(issue.updated_at)}`),
        issue.closed_at ? el("span", {}, `Closed ${formatShortDate(issue.closed_at)}`) : null,
        issue.claim_expires_at ? el("span", {}, `Lease until ${formatDateTime(issue.claim_expires_at)}`) : null
      ),
      el(
        "button",
        {
          type: "button",
          class: "btn btn-danger btn-sm",
          onClick: async () => {
            if (!window.confirm(`Delete issue ${issue.id}?`)) return;
            try {
              await apiFetch(`/issues/${encodeURIComponent(issue.id)}`, { method: "DELETE" });
              closeIssueDetail();
              await loadIssues();
            } catch (err) {
              showBanner(`Failed to delete: ${err.message}`);
            }
          },
        },
        "Delete issue"
      )
    );
  }

  // ==================== Master Render ====================
  function render() {
    issueCountEl.textContent = String(state.issues.length);
    renderBreadcrumb();
    renderFilterChips();
    renderInspector();

    const hasProject = Boolean(state.projectId);
    const showingDetail = Boolean(state.selectedIssueId);

    filterBar.classList.toggle("hidden", !state.filtersOpen || showingDetail);
    btnToggleFilters.setAttribute("aria-expanded", String(state.filtersOpen));

    if (!hasProject) {
      boardView.classList.add("hidden");
      tableView.classList.add("hidden");
      tagsView.classList.add("hidden");
      graphView.classList.add("hidden");
      activityView.classList.add("hidden");
      detailView.classList.add("hidden");
      emptyStateEl.textContent = state.token
        ? "No projects found. Click '+' next to Projects in the sidebar to create one."
        : "Set your API token to connect to Tasklist.";
      emptyStateEl.classList.remove("hidden");
      return;
    }

    emptyStateEl.classList.add("hidden");
    detailView.classList.toggle("hidden", !showingDetail);
    boardView.classList.toggle("hidden", showingDetail || state.view !== "board");
    tableView.classList.toggle("hidden", showingDetail || state.view !== "table");
    tagsView.classList.toggle("hidden", showingDetail || state.view !== "tags");
    graphView.classList.toggle("hidden", showingDetail || state.view !== "graph");
    activityView.classList.toggle("hidden", showingDetail || state.view !== "activity");

    if (showingDetail) {
      if (state.selectedIssueDetail) renderIssueDetailPage(state.selectedIssueDetail);
    } else if (state.view === "board") {
      renderBoard();
    } else if (state.view === "table") {
      renderTable();
    } else if (state.view === "tags") {
      renderTagsView();
    } else if (state.view === "graph") {
      renderGraph();
    } else if (state.view === "activity") {
      renderActivityView();
    }
  }

  function openCreateDialog(defaultState = "open", defaultTags = []) {
    if (!state.projectId) {
      showBanner("Select or create a project before creating an issue.");
      return;
    }
    createForm.reset();
    document.getElementById("create-state").value = defaultState;
    if (defaultTags && defaultTags.length > 0) {
      document.getElementById("create-tags").value = defaultTags.join(", ");
    }
    const author = localStorage.getItem(STORAGE_AUTHOR) || "";
    if (author) document.getElementById("create-created-by").value = author;
    createError.classList.add("hidden");
    createDialog.showModal();
    document.getElementById("create-title").focus();
  }

  // ==================== Event Listeners ====================
  projectSelect.addEventListener("change", () => selectProject(projectSelect.value));

  sidebarViews.querySelectorAll(".nav-item[data-preset]").forEach((btn) => {
    btn.addEventListener("click", () => {
      closeSidebarIfNarrow();
      state.preset = btn.dataset.preset;
      state.selectedIssueId = null;
      state.selectedIssueDetail = null;
      if (state.preset === "mine" && !localStorage.getItem(STORAGE_AUTHOR)) {
        getAuthor(true);
      }
      loadIssues();
    });
  });

  btnViewBoard.addEventListener("click", () => setView("board"));
  btnViewTable.addEventListener("click", () => setView("table"));
  btnViewTags.addEventListener("click", () => setView("tags"));
  btnViewGraph.addEventListener("click", () => setView("graph"));
  btnViewActivity.addEventListener("click", () => setView("activity"));

  document.getElementById("rail-home").addEventListener("click", () => closeIssueDetail());
  document.getElementById("rail-new-issue").addEventListener("click", () => openCreateDialog());
  document.getElementById("rail-search").addEventListener("click", () => {
    state.selectedIssueId = null;
    state.filtersOpen = true;
    render();
    filterInputs.q.focus();
  });
  document.getElementById("rail-issues").addEventListener("click", () => setView("board"));
  const railTagsBtn = document.getElementById("rail-tags");
  if (railTagsBtn) railTagsBtn.addEventListener("click", () => setView("tags"));
  document.getElementById("rail-graph").addEventListener("click", () => setView("graph"));
  document.getElementById("rail-activity").addEventListener("click", () => setView("activity"));

  btnNewIssue.addEventListener("click", () => openCreateDialog());
  btnRefresh.addEventListener("click", () => loadIssues());
  btnAuth.addEventListener("click", () => openAuthModal());
  btnAuthor.addEventListener("click", () => {
    const next = window.prompt("Author / agent identity:", localStorage.getItem(STORAGE_AUTHOR) || "web-user");
    if (next !== null) {
      localStorage.setItem(STORAGE_AUTHOR, next.trim());
      updateAuthorAvatar();
    }
  });

  btnToggleFilters.addEventListener("click", () => {
    state.filtersOpen = !state.filtersOpen;
    render();
    if (state.filtersOpen) filterInputs.q.focus();
  });

  function applyTheme(theme) {
    const mode = theme === "dark" ? "dark" : "light";
    document.documentElement.dataset.theme = mode;
    localStorage.setItem(STORAGE_THEME, mode);
    const isDark = mode === "dark";
    if (btnToggleTheme) {
      btnToggleTheme.setAttribute("aria-pressed", String(isDark));
      const label = isDark ? "Switch to light theme" : "Switch to dark theme";
      btnToggleTheme.setAttribute("aria-label", label);
      btnToggleTheme.setAttribute("title", label);
      const moon = btnToggleTheme.querySelector(".icon-moon");
      const sun = btnToggleTheme.querySelector(".icon-sun");
      if (moon) moon.classList.toggle("hidden", isDark);
      if (sun) sun.classList.toggle("hidden", !isDark);
    }
    if (state.view === "graph" && !state.selectedIssueId && state.graph) {
      renderGraph();
    }
  }

  if (btnToggleTheme) {
    btnToggleTheme.addEventListener("click", () => {
      const next = document.documentElement.dataset.theme === "dark" ? "light" : "dark";
      applyTheme(next);
    });
  }

  btnToggleInspector.addEventListener("click", () => {
    state.inspectorOpen = !state.inspectorOpen;
    localStorage.setItem(STORAGE_INSPECTOR, String(state.inspectorOpen));
    renderInspector();
  });

  function renderSidebarVisibility() {
    const isOpen = !!state.sidebarOpen;
    const isNarrow = narrowViewportQuery.matches;
    sidebar.classList.toggle("collapsed", !isOpen);
    if (sidebarBackdrop) {
      sidebarBackdrop.classList.toggle("hidden", !(isOpen && isNarrow));
    }
    if (btnToggleSidebar) {
      btnToggleSidebar.setAttribute("aria-expanded", String(isOpen));
      btnToggleSidebar.setAttribute("aria-pressed", String(isOpen));
      const label = isOpen ? "Hide sidebar ([)" : "Show sidebar ([)";
      btnToggleSidebar.setAttribute("title", label);
      btnToggleSidebar.setAttribute("aria-label", isOpen ? "Hide sidebar" : "Show sidebar");
    }
  }

  function setSidebarOpen(open, { persist = true } = {}) {
    state.sidebarOpen = !!open;
    if (persist && !narrowViewportQuery.matches) {
      localStorage.setItem(STORAGE_SIDEBAR, String(state.sidebarOpen));
    }
    renderSidebarVisibility();
  }

  function closeSidebarIfNarrow() {
    if (narrowViewportQuery.matches && state.sidebarOpen) {
      setSidebarOpen(false, { persist: false });
    }
  }

  if (btnToggleSidebar) {
    btnToggleSidebar.addEventListener("click", () => setSidebarOpen(!state.sidebarOpen));
  }
  if (btnCloseSidebar) {
    btnCloseSidebar.addEventListener("click", () => setSidebarOpen(false));
  }
  if (sidebarBackdrop) {
    sidebarBackdrop.addEventListener("click", () => setSidebarOpen(false, { persist: false }));
  }
  narrowViewportQuery.addEventListener("change", (e) => {
    if (e.matches) {
      setSidebarOpen(false, { persist: false });
    } else {
      setSidebarOpen(localStorage.getItem(STORAGE_SIDEBAR) !== "false", { persist: false });
    }
  });

  // Create Project Dialog
  btnNewProject.addEventListener("click", () => {
    projectForm.reset();
    projectError.classList.add("hidden");
    projectDialog.showModal();
    document.getElementById("proj-slug").focus();
  });
  projectClose.addEventListener("click", () => projectDialog.close());
  projectCancel.addEventListener("click", () => projectDialog.close());
  projectDialog.addEventListener("click", (e) => {
    if (e.target === projectDialog) projectDialog.close();
  });
  projectForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    projectError.classList.add("hidden");
    try {
      const created = await apiFetch("/projects", {
        method: "POST",
        body: {
          id: document.getElementById("proj-slug").value.trim(),
          name: document.getElementById("proj-name").value.trim() || null,
          prefix: document.getElementById("proj-prefix").value.trim() || null,
          description: document.getElementById("proj-desc").value.trim() || null,
        },
      });
      projectDialog.close();
      state.projectId = created.id;
      localStorage.setItem(STORAGE_PROJECT, created.id);
      await loadProjects();
    } catch (err) {
      projectError.textContent = err.message;
      projectError.classList.remove("hidden");
    }
  });

  // Create Issue Dialog
  createClose.addEventListener("click", () => createDialog.close());
  createCancel.addEventListener("click", () => createDialog.close());
  createDialog.addEventListener("click", (e) => {
    if (e.target === createDialog) createDialog.close();
  });
  createForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    createError.classList.add("hidden");
    try {
      const metadata = parseKvString(document.getElementById("create-meta").value);
      const tags = document
        .getElementById("create-tags")
        .value.split(",")
        .map((t) => t.trim())
        .filter(Boolean);
      const payload = {
        id: document.getElementById("create-id").value.trim() || null,
        title: document.getElementById("create-title").value.trim(),
        issue_type: document.getElementById("create-type").value.trim() || undefined,
        priority: Number(document.getElementById("create-priority").value),
        state: document.getElementById("create-state").value,
        assignee: document.getElementById("create-assignee").value.trim() || null,
        created_by: document.getElementById("create-created-by").value.trim() || null,
        source_repo: document.getElementById("create-source-repo").value.trim() || null,
        external_ref: document.getElementById("create-external-ref").value.trim() || null,
        discovered_from_session:
          document.getElementById("create-discovered-session").value.trim() || null,
        pr_id: document.getElementById("create-pr-id").value.trim() || null,
        pr_url: document.getElementById("create-pr-url").value.trim() || null,
        tags,
        metadata,
        description: document.getElementById("create-desc").value.trim() || null,
      };
      const created = await apiFetch(
        `/projects/${encodeURIComponent(state.projectId)}/issues`,
        { method: "POST", body: payload }
      );
      createDialog.close();
      await loadIssues();
      openIssueDetail(created.issue ? created.issue.id : created.id);
    } catch (err) {
      createError.textContent = err.message;
      createError.classList.remove("hidden");
    }
  });

  // Auth Dialog
  authClose.addEventListener("click", () => authDialog.close());
  authDialog.addEventListener("click", (e) => {
    if (e.target === authDialog) authDialog.close();
  });
  authClear.addEventListener("click", () => {
    state.token = "";
    localStorage.removeItem(STORAGE_TOKEN);
    authInput.value = "";
    authDialog.close();
    state.projects = [];
    state.projectId = "";
    state.allProjectIssues = [];
    state.issues = [];
    renderSidebarProjects();
    render();
  });
  authForm.addEventListener("submit", async (e) => {
    e.preventDefault();
    const token = authInput.value.trim();
    if (!token) return;
    state.token = token;
    localStorage.setItem(STORAGE_TOKEN, token);
    authError.classList.add("hidden");
    try {
      await loadProjects();
      authDialog.close();
    } catch {
      // openAuthModal displays error
    }
  });

  // Table sort
  document.querySelectorAll(".issues-table thead th[data-sort]").forEach((th) => {
    th.addEventListener("click", () => {
      const key = th.getAttribute("data-sort");
      if (state.sortKey === key) {
        state.sortDir = state.sortDir === "asc" ? "desc" : "asc";
      } else {
        state.sortKey = key;
        state.sortDir = "asc";
      }
      renderTable();
    });
  });

  // Filter inputs
  function scheduleFilterReload() {
    clearTimeout(filterDebounceTimer);
    filterDebounceTimer = setTimeout(() => loadIssues(), 220);
  }
  for (const key of [
    "q",
    "issue_type",
    "tag",
    "assignee",
    "created_by",
    "source_repo",
    "discovered_from_session",
    "pr_id",
    "session_id",
    "machine_name",
    "meta",
  ]) {
    filterInputs[key].addEventListener("input", (e) => {
      state.filters[key] = e.target.value;
      scheduleFilterReload();
    });
  }
  for (const key of ["state", "priority"]) {
    filterInputs[key].addEventListener("change", (e) => {
      state.filters[key] = e.target.value;
      loadIssues();
    });
  }
  filterInputs.unassigned.addEventListener("change", (e) => {
    state.filters.unassigned = e.target.checked;
    filterInputs.assignee.disabled = e.target.checked;
    loadIssues();
  });

  // Keyboard shortcuts
  document.addEventListener("keydown", (e) => {
    const tag = (e.target && e.target.tagName) || "";
    if (["INPUT", "TEXTAREA", "SELECT"].includes(tag) || authDialog.open || createDialog.open || projectDialog.open) {
      return;
    }
    if (e.key === "Escape") {
      if (narrowViewportQuery.matches && state.sidebarOpen) {
        setSidebarOpen(false, { persist: false });
      } else if (state.selectedIssueId) {
        closeIssueDetail();
      }
    } else if (e.key === "[" && !e.metaKey && !e.ctrlKey && !e.altKey) {
      e.preventDefault();
      setSidebarOpen(!state.sidebarOpen);
    } else if (e.key === "c" && !e.metaKey && !e.ctrlKey) {
      e.preventDefault();
      openCreateDialog();
    } else if (e.key === "/") {
      e.preventDefault();
      state.selectedIssueId = null;
      state.filtersOpen = true;
      render();
      filterInputs.q.focus();
    }
  });

  // Live SSE auto-refresh
  let sseController = null;
  let sseReconnectTimer = null;
  let sseRefreshTimer = null;

  function disconnectEventStream() {
    clearTimeout(sseReconnectTimer);
    if (sseController) {
      sseController.abort();
      sseController = null;
    }
  }

  async function connectEventStream() {
    disconnectEventStream();
    if (!state.token || !state.projectId) return;

    const controller = new AbortController();
    sseController = controller;
    const url = `/api/v1/events?project=${encodeURIComponent(state.projectId)}`;

    try {
      const resp = await fetch(url, {
        headers: {
          Authorization: `Bearer ${state.token}`,
          Accept: "text/event-stream",
        },
        signal: controller.signal,
      });
      if (!resp.ok || !resp.body) return;

      const reader = resp.body.getReader();
      const decoder = new TextDecoder();
      let buffer = "";

      while (true) {
        const { value, done } = await reader.read();
        if (done) break;
        buffer += decoder.decode(value, { stream: true });
        let idx;
        while ((idx = buffer.indexOf("\n\n")) !== -1) {
          const chunk = buffer.slice(0, idx);
          buffer = buffer.slice(idx + 2);
          if (chunk.includes("data:")) {
            clearTimeout(sseRefreshTimer);
            sseRefreshTimer = setTimeout(() => loadIssues(), 180);
          }
        }
      }
    } catch (err) {
      if (err && err.name === "AbortError") return;
    }

    if (sseController === controller && state.token && state.projectId) {
      sseReconnectTimer = setTimeout(() => connectEventStream(), 3000);
    }
  }

  window.TL_UI = { state, apiFetch, loadProjects, loadIssues, render, openIssueDetail, el };

  // Boot
  (async function init() {
    applyTheme(localStorage.getItem(STORAGE_THEME) || "light");
    renderSidebarVisibility();
    updateAuthorAvatar();
    setView(state.view);
    await checkHealth();
    if (state.token) {
      try {
        await loadProjects();
      } catch {
        // handled in apiFetch
      }
    } else {
      renderSidebarProjects();
      render();
      openAuthModal();
    }
  })();
})();
