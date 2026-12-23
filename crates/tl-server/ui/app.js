(() => {
  const STORAGE_TOKEN = "tl_api_token";
  const STORAGE_PROJECT = "tl_project";
  const STORAGE_VIEW = "tl_view";

  const STATES = ["open", "processing", "review", "done", "closed"];
  const STATE_ORDER = Object.fromEntries(STATES.map((s, i) => [s, i]));

  const state = {
    token: localStorage.getItem(STORAGE_TOKEN) || "",
    projects: [],
    projectId: localStorage.getItem(STORAGE_PROJECT) || "",
    issues: [],
    view: localStorage.getItem(STORAGE_VIEW) === "table" ? "table" : "board",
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
      pr_id: "",
      session_id: "",
      machine_name: "",
      meta: "",
    },
  };

  // Elements
  const statusEl = document.getElementById("server-status");
  const projectSelect = document.getElementById("project-select");
  const btnViewBoard = document.getElementById("btn-view-board");
  const btnViewTable = document.getElementById("btn-view-table");
  const btnRefresh = document.getElementById("btn-refresh");
  const btnAuth = document.getElementById("btn-auth");
  const bannerEl = document.getElementById("banner");
  const issueCountEl = document.getElementById("issue-count");
  const boardView = document.getElementById("board-view");
  const tableView = document.getElementById("table-view");
  const tableBody = document.getElementById("table-body");
  const emptyStateEl = document.getElementById("empty-state");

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
    pr_id: document.getElementById("filter-pr"),
    session_id: document.getElementById("filter-session"),
    machine_name: document.getElementById("filter-machine"),
    meta: document.getElementById("filter-meta"),
  };
  const activeFiltersEl = document.getElementById("active-filters");
  let filterDebounceTimer = null;

  const issueDrawer = document.getElementById("issue-drawer");
  const drawerBadges = document.getElementById("drawer-badges");
  const drawerTitle = document.getElementById("drawer-title");
  const drawerContent = document.getElementById("drawer-content");
  const drawerClose = document.getElementById("drawer-close");

  function el(tag, attrs = {}, ...children) {
    const node = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) {
      if (v === null || v === undefined || v === false) continue;
      if (k === "class") node.className = v;
      else if (k.startsWith("on") && typeof v === "function") {
        node.addEventListener(k.slice(2).toLowerCase(), v);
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

  function showBanner(msg) {
    if (!msg) {
      bannerEl.classList.add("hidden");
      bannerEl.textContent = "";
    } else {
      bannerEl.textContent = msg;
      bannerEl.classList.remove("hidden");
    }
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
    if (!authDialog.open) {
      authDialog.showModal();
    }
    authInput.focus();
  }

  async function apiFetch(path) {
    if (!state.token) {
      openAuthModal("Please enter your API token to continue.");
      throw new Error("Missing API token");
    }
    const resp = await fetch(`/api/v1${path}`, {
      headers: { Authorization: `Bearer ${state.token}` },
    });
    if (resp.status === 401) {
      openAuthModal("Invalid or expired API token (401 Unauthorized).");
      throw new Error("Unauthorized");
    }
    if (!resp.ok) {
      const text = await resp.text();
      throw new Error(`HTTP ${resp.status}: ${text}`);
    }
    return resp.json();
  }

  async function checkHealth() {
    try {
      const resp = await fetch("/health");
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      const data = await resp.json();
      statusEl.textContent = `Connected (v${data.version})`;
      statusEl.className = "status ok";
    } catch (err) {
      statusEl.textContent = `Disconnected`;
      statusEl.className = "status err";
    }
  }

  async function loadProjects() {
    showBanner("");
    const projects = await apiFetch("/projects");
    state.projects = projects;

    projectSelect.innerHTML = "";
    if (projects.length === 0) {
      projectSelect.append(el("option", { value: "" }, "No projects"));
      projectSelect.disabled = true;
      state.projectId = "";
      state.issues = [];
      render();
      return;
    }

    projectSelect.disabled = false;
    for (const p of projects) {
      projectSelect.append(el("option", { value: p.id }, `${p.name} (${p.id})`));
    }

    const exists = projects.some((p) => p.id === state.projectId);
    state.projectId = exists ? state.projectId : projects[0].id;
    projectSelect.value = state.projectId;
    localStorage.setItem(STORAGE_PROJECT, state.projectId);

    await loadIssues();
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
    if (f.pr_id.trim()) qs.set("pr_id", f.pr_id.trim());
    if (f.session_id.trim()) qs.set("session_id", f.session_id.trim());
    if (f.machine_name.trim()) qs.set("machine_name", f.machine_name.trim());
    if (f.meta.trim()) qs.set("meta", f.meta.trim());
    return qs;
  }

  function renderFilterChips() {
    activeFiltersEl.innerHTML = "";
    const f = state.filters;
    const chips = [];
    const addChip = (label, clearFn) => chips.push({ label, clearFn });

    if (f.q.trim()) addChip(`q="${f.q.trim()}"`, () => { f.q = ""; filterInputs.q.value = ""; });
    if (f.state) addChip(`state=${f.state}`, () => { f.state = ""; filterInputs.state.value = ""; });
    if (f.priority !== "") addChip(`priority=P${f.priority}`, () => { f.priority = ""; filterInputs.priority.value = ""; });
    if (f.issue_type.trim()) addChip(`type=${f.issue_type.trim()}`, () => { f.issue_type = ""; filterInputs.issue_type.value = ""; });
    if (f.tag.trim()) addChip(`tag=${f.tag.trim()}`, () => { f.tag = ""; filterInputs.tag.value = ""; });
    if (f.unassigned) addChip("unassigned", () => { f.unassigned = false; filterInputs.unassigned.checked = false; filterInputs.assignee.disabled = false; });
    else if (f.assignee.trim()) addChip(`assignee=${f.assignee.trim()}`, () => { f.assignee = ""; filterInputs.assignee.value = ""; });
    if (f.pr_id.trim()) addChip(`pr=${f.pr_id.trim()}`, () => { f.pr_id = ""; filterInputs.pr_id.value = ""; });
    if (f.session_id.trim()) addChip(`session=${f.session_id.trim()}`, () => { f.session_id = ""; filterInputs.session_id.value = ""; });
    if (f.machine_name.trim()) addChip(`machine=${f.machine_name.trim()}`, () => { f.machine_name = ""; filterInputs.machine_name.value = ""; });
    if (f.meta.trim()) addChip(`meta=${f.meta.trim()}`, () => { f.meta = ""; filterInputs.meta.value = ""; });

    if (chips.length === 0) {
      activeFiltersEl.classList.add("hidden");
      return;
    }

    activeFiltersEl.classList.remove("hidden");
    for (const c of chips) {
      activeFiltersEl.append(
        el(
          "span",
          { class: "filter-chip" },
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
          class: "btn btn-ghost",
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
    state.filters[key] = val;
    if (filterInputs[key]) filterInputs[key].value = val;
    loadIssues();
  }

  async function loadIssues() {
    renderFilterChips();
    if (!state.projectId) {
      state.issues = [];
      render();
      return;
    }
    showBanner("");
    try {
      const qs = buildIssuesQuery();
      state.issues = await apiFetch(
        `/projects/${encodeURIComponent(state.projectId)}/issues?${qs}`
      );
      render();
    } catch (err) {
      if (err.message !== "Unauthorized" && err.message !== "Missing API token") {
        showBanner(`Failed to load issues: ${err.message}`);
      }
    }
  }

  function setView(view) {
    state.view = view === "table" ? "table" : "board";
    localStorage.setItem(STORAGE_VIEW, state.view);
    btnViewBoard.setAttribute("aria-pressed", String(state.view === "board"));
    btnViewTable.setAttribute("aria-pressed", String(state.view === "table"));
    render();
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

  function formatDate(iso) {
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

  function renderPrElement(issue) {
    if (!issue.pr_id && !issue.pr_url) return null;
    const label = issue.pr_id || "PR";
    if (issue.pr_url) {
      return el(
        "a",
        {
          class: "pr-pill",
          href: issue.pr_url,
          target: "_blank",
          rel: "noopener noreferrer",
        },
        label
      );
    }
    return el("span", { class: "pr-pill" }, label);
  }

  function renderBoard() {
    boardView.innerHTML = "";
    const grouped = Object.fromEntries(STATES.map((s) => [s, []]));
    for (const issue of state.issues) {
      if (grouped[issue.state]) grouped[issue.state].push(issue);
    }

    for (const st of STATES) {
      const colIssues = grouped[st].sort(
        (a, b) => a.priority - b.priority || parseIssueNum(a.id) - parseIssueNum(b.id)
      );
      const cards = colIssues.map((issue) => {
        const metaEntries = Object.entries(issue.metadata || {});
        return el(
          "article",
          {
            class: "issue-card",
            "data-issue-id": issue.id,
            onClick: () => openIssueDetail(issue.id),
          },
          el(
            "div",
            { class: "card-top" },
            el("span", { class: "issue-id" }, issue.id),
            el(
              "div",
              { class: "card-meta" },
              el("span", { class: `badge p-${issue.priority}` }, `P${issue.priority}`),
              el("span", { class: "badge" }, issue.issue_type)
            )
          ),
          el("h3", { class: "card-title" }, issue.title),
          el(
            "div",
            { class: "card-meta" },
            issue.assignee ? el("span", {}, `@${issue.assignee}`) : null,
            renderPrElement(issue),
            ...(issue.tags || []).map((t) =>
              el(
                "span",
                {
                  class: "tag-pill clickable-pill",
                  title: `Filter by tag ${t}`,
                  onClick: (e) => {
                    e.stopPropagation();
                    applyQuickFilter("tag", t);
                  },
                },
                t
              )
            ),
            ...metaEntries.map(([k, v]) =>
              el(
                "span",
                {
                  class: "badge clickable-pill",
                  title: `Filter by ${k}=${v}`,
                  onClick: (e) => {
                    e.stopPropagation();
                    applyQuickFilter("meta", `${k}=${v}`);
                  },
                },
                `${k}=${v}`
              )
            )
          )
        );
      });

      boardView.append(
        el(
          "div",
          { class: "kanban-col", "data-state": st },
          el(
            "div",
            { class: "kanban-col-header" },
            el("span", { class: `state-${st}` }, st),
            el("span", { class: "col-count" }, String(colIssues.length))
          ),
          el("div", { class: "kanban-cards" }, ...cards)
        )
      );
    }
  }

  function renderTable() {
    tableBody.innerHTML = "";
    const sorted = getSortedIssues(state.issues);

    document.querySelectorAll(".issues-table thead th[data-sort]").forEach((th) => {
      const key = th.getAttribute("data-sort");
      if (key === state.sortKey) {
        th.setAttribute("aria-sort", state.sortDir === "asc" ? "ascending" : "descending");
      } else {
        th.setAttribute("aria-sort", "none");
      }
    });

    for (const issue of sorted) {
      tableBody.append(
        el(
          "tr",
          {
            "data-issue-id": issue.id,
            onClick: () => openIssueDetail(issue.id),
          },
          el("td", {}, el("span", { class: "issue-id" }, issue.id)),
          el("td", {}, el("span", { class: `badge p-${issue.priority}` }, `P${issue.priority}`)),
          el("td", {}, el("span", { class: `badge state-${issue.state}` }, issue.state)),
          el("td", {}, el("span", { class: "badge" }, issue.issue_type)),
          el("td", {}, issue.title),
          el("td", {}, issue.assignee || "-"),
          el("td", {}, renderPrElement(issue) || "-"),
          el(
            "td",
            {},
            el(
              "div",
              { class: "card-meta" },
              ...(issue.tags || []).map((t) => el("span", { class: "tag-pill" }, t))
            )
          ),
          el("td", { class: "muted" }, formatDate(issue.updated_at))
        )
      );
    }
  }

  function render() {
    const count = state.issues.length;
    issueCountEl.textContent = `${count} issue${count === 1 ? "" : "s"}`;

    if (!state.projectId) {
      boardView.classList.add("hidden");
      tableView.classList.add("hidden");
      emptyStateEl.textContent = state.token
        ? "No projects found. Create one with `tl init <slug>`."
        : "Set your API token to load projects.";
      emptyStateEl.classList.remove("hidden");
      return;
    }

    emptyStateEl.classList.add("hidden");
    if (state.view === "board") {
      boardView.classList.remove("hidden");
      tableView.classList.add("hidden");
      renderBoard();
    } else {
      boardView.classList.add("hidden");
      tableView.classList.remove("hidden");
      renderTable();
    }
  }

  // Event listeners
  projectSelect.addEventListener("change", () => {
    state.projectId = projectSelect.value;
    localStorage.setItem(STORAGE_PROJECT, state.projectId);
    loadIssues();
  });

  btnViewBoard.addEventListener("click", () => setView("board"));
  btnViewTable.addEventListener("click", () => setView("table"));
  btnRefresh.addEventListener("click", () => loadIssues());
  btnAuth.addEventListener("click", () => openAuthModal());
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
    state.issues = [];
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
      // openAuthModal already displayed the error
    }
  });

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

  // Filter listeners
  function scheduleFilterReload() {
    clearTimeout(filterDebounceTimer);
    filterDebounceTimer = setTimeout(() => loadIssues(), 220);
  }

  for (const key of ["q", "issue_type", "tag", "assignee", "pr_id", "session_id", "machine_name", "meta"]) {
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

  async function openIssueDetail(issueId) {
    drawerBadges.innerHTML = "";
    drawerTitle.textContent = issueId;
    drawerContent.innerHTML = "";
    drawerContent.append(el("p", { class: "muted" }, "Loading issue details…"));
    if (!issueDrawer.open) {
      issueDrawer.showModal();
    }

    try {
      const detail = await apiFetch(`/issues/${encodeURIComponent(issueId)}`);
      renderIssueDetail(detail);
    } catch (err) {
      drawerContent.innerHTML = "";
      drawerContent.append(el("p", { class: "error-text" }, `Failed to load issue: ${err.message}`));
    }
  }

  function renderIssueDetail(detail) {
    const issue = detail.issue || detail;
    drawerBadges.innerHTML = "";
    drawerBadges.append(
      el("span", { class: "issue-id" }, issue.id),
      el("span", { class: `badge p-${issue.priority}` }, `P${issue.priority}`),
      el("span", { class: `badge state-${issue.state}` }, issue.state),
      el("span", { class: "badge" }, issue.issue_type)
    );
    drawerTitle.textContent = issue.title;
    drawerContent.innerHTML = "";

    // Overview grid
    const prNode = renderPrElement(issue) || el("span", { class: "muted" }, "-");
    const tagsNode =
      issue.tags && issue.tags.length > 0
        ? el(
            "div",
            { class: "card-meta" },
            ...issue.tags.map((t) => el("span", { class: "tag-pill" }, t))
          )
        : el("span", { class: "muted" }, "-");

    drawerContent.append(
      el(
        "div",
        { class: "detail-grid" },
        el("div", { class: "detail-kv" }, el("span", { class: "k" }, "Project"), el("span", {}, issue.project_id)),
        el("div", { class: "detail-kv" }, el("span", { class: "k" }, "Assignee"), el("span", {}, issue.assignee || "Unassigned")),
        el("div", { class: "detail-kv" }, el("span", { class: "k" }, "PR"), prNode),
        el("div", { class: "detail-kv" }, el("span", { class: "k" }, "Tags"), tagsNode),
        el("div", { class: "detail-kv" }, el("span", { class: "k" }, "Created"), el("span", {}, formatDate(issue.created_at))),
        el("div", { class: "detail-kv" }, el("span", { class: "k" }, "Updated"), el("span", {}, formatDate(issue.updated_at))),
        issue.closed_at
          ? el("div", { class: "detail-kv" }, el("span", { class: "k" }, "Closed"), el("span", {}, formatDate(issue.closed_at)))
          : null
      )
    );

    // Description
    if (issue.description && issue.description.trim()) {
      drawerContent.append(
        el(
          "section",
          { class: "drawer-section" },
          el("h3", {}, "Description"),
          el("p", { class: "detail-desc" }, issue.description)
        )
      );
    }

    // Metadata
    const metaEntries = Object.entries(issue.metadata || {});
    if (metaEntries.length > 0) {
      drawerContent.append(
        el(
          "section",
          { class: "drawer-section" },
          el("h3", {}, `Metadata (${metaEntries.length})`),
          el(
            "table",
            { class: "meta-table" },
            el(
              "tbody",
              {},
              ...metaEntries.map(([k, v]) => el("tr", {}, el("td", {}, k), el("td", {}, v)))
            )
          )
        )
      );
    }

    // Relations
    const relations = detail.relations || [];
    if (relations.length > 0) {
      drawerContent.append(
        el(
          "section",
          { class: "drawer-section" },
          el("h3", {}, `Relations (${relations.length})`),
          el(
            "div",
            { class: "rel-list" },
            ...relations.map((r) => {
              const isOutgoing = r.from_issue_id === issue.id;
              const otherId = isOutgoing ? r.to_issue_id : r.from_issue_id;
              return el(
                "div",
                { class: "rel-item" },
                isOutgoing
                  ? [
                      el("span", { class: "muted" }, r.from_issue_id),
                      el("span", { class: "badge" }, r.relation_type),
                      el("button", { type: "button", class: "link-btn", onClick: () => openIssueDetail(otherId) }, otherId),
                    ]
                  : [
                      el("button", { type: "button", class: "link-btn", onClick: () => openIssueDetail(otherId) }, otherId),
                      el("span", { class: "badge" }, r.relation_type),
                      el("span", { class: "muted" }, r.to_issue_id),
                    ]
              );
            })
          )
        )
      );
    }

    // Commits
    const commits = detail.commits || [];
    if (commits.length > 0) {
      drawerContent.append(
        el(
          "section",
          { class: "drawer-section" },
          el("h3", {}, `Commits (${commits.length})`),
          el(
            "div",
            { class: "timeline-list" },
            ...commits.map((c) =>
              el(
                "div",
                { class: "timeline-item" },
                el(
                  "div",
                  { class: "timeline-meta" },
                  el("code", { title: c.sha }, c.sha.slice(0, 10)),
                  c.branch ? el("span", { class: "badge" }, c.branch) : null,
                  el("span", {}, formatDate(c.created_at))
                ),
                c.message ? el("div", {}, c.message) : null
              )
            )
          )
        )
      );
    }

    // Agent Sessions
    const sessions = detail.sessions || [];
    if (sessions.length > 0) {
      drawerContent.append(
        el(
          "section",
          { class: "drawer-section" },
          el("h3", {}, `Agent Sessions (${sessions.length})`),
          el(
            "div",
            { class: "timeline-list" },
            ...sessions.map((s) =>
              el(
                "div",
                { class: "timeline-item" },
                el(
                  "div",
                  { class: "timeline-meta" },
                  el("span", { class: "badge" }, s.machine_name),
                  el("code", {}, s.session_id),
                  el("span", {}, `by ${s.author}`),
                  el("span", {}, formatDate(s.created_at))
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
          )
        )
      );
    }

    // Logs
    const logs = detail.logs || [];
    if (logs.length > 0) {
      drawerContent.append(
        el(
          "section",
          { class: "drawer-section" },
          el("h3", {}, `Logs (${logs.length})`),
          el(
            "div",
            { class: "timeline-list" },
            ...logs.map((l) =>
              el(
                "div",
                { class: "timeline-item" },
                el(
                  "div",
                  { class: "timeline-meta" },
                  el("strong", {}, l.author),
                  el("span", {}, formatDate(l.created_at))
                ),
                el("div", {}, l.message)
              )
            )
          )
        )
      );
    }
  }

  drawerClose.addEventListener("click", () => issueDrawer.close());
  issueDrawer.addEventListener("click", (e) => {
    if (e.target === issueDrawer) issueDrawer.close();
  });

  // Expose state/hooks for subsequent UI extensions
  window.TL_UI = { state, apiFetch, loadProjects, loadIssues, render, openIssueDetail, el };

  // Boot
  (async function init() {
    setView(state.view);
    await checkHealth();
    if (state.token) {
      try {
        await loadProjects();
      } catch {
        // handled in apiFetch
      }
    } else {
      render();
      openAuthModal();
    }
  })();
})();
