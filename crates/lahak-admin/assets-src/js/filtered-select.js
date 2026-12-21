(() => {
  "use strict";

  const READY_ATTRIBUTE = "data-filtered-select-ready";
  const MANAGED_ATTRIBUTES = new Set([
    "id",
    "name",
    "multiple",
    "size",
    "required",
    "disabled",
    "readonly",
  ]);

  let fallbackCounter = 0;

  function createArrow(symbol) {
    const arrow = document.createElement("span");
    arrow.className = "filtered-select-arrow";
    arrow.setAttribute("aria-hidden", "true");
    arrow.textContent = symbol;
    return arrow;
  }

  function initFilteredSelect(root) {
    if (root.getAttribute(READY_ATTRIBUTE) === "true") {
      return;
    }

    const original = root.querySelector("select[multiple]");
    if (!original) {
      return;
    }
    root.setAttribute(READY_ATTRIBUTE, "true");

    const labels = {
      available: root.dataset.labelAvailable || "Available",
      chosen: root.dataset.labelChosen || "Chosen",
      filter: root.dataset.labelFilter || "Filter",
      filterPlaceholder: root.dataset.labelFilterPlaceholder || "Filter…",
      add: root.dataset.labelAdd || "Add selected",
      remove: root.dataset.labelRemove || "Remove selected",
      required:
        root.dataset.labelRequired || "Select at least one option.",
    };

    const isDisabled = original.disabled;
    const isRequired = original.required;
    const baseId = original.id || `filtered-select-${++fallbackCounter}`;
    const fieldName = original.getAttribute("name");
    const requestedSize = Number.parseInt(original.getAttribute("size") || "8", 10);
    const size = Number.isFinite(requestedSize) && requestedSize > 0 ? requestedSize : 8;
    const hasReadonly = original.hasAttribute("readonly");

    const extraAttributes = [];
    for (const attribute of Array.from(original.attributes)) {
      if (!MANAGED_ATTRIBUTES.has(attribute.name)) {
        extraAttributes.push([attribute.name, attribute.value]);
      }
    }

    const availablePanel = document.createElement("div");
    availablePanel.className = "filtered-select-panel filtered-select-panel-available";

    const availableHeading = document.createElement("label");
    availableHeading.className = "filtered-select-heading";
    availableHeading.htmlFor = `${baseId}_available`;
    availableHeading.textContent = labels.available;

    const filterInput = document.createElement("input");
    filterInput.type = "search";
    filterInput.className = "filtered-select-filter";
    filterInput.placeholder = labels.filterPlaceholder;
    filterInput.setAttribute("aria-label", labels.filter);
    filterInput.autocomplete = "off";
    filterInput.disabled = isDisabled;

    const availableSelect = document.createElement("select");
    availableSelect.id = `${baseId}_available`;
    availableSelect.className = "filtered-select-list";
    availableSelect.multiple = true;
    availableSelect.size = size;
    availableSelect.disabled = isDisabled;

    availablePanel.append(availableHeading, filterInput, availableSelect);

    const actions = document.createElement("div");
    actions.className = "filtered-select-actions";

    const addButton = document.createElement("button");
    addButton.type = "button";
    addButton.className = "filtered-select-move filtered-select-add";
    addButton.title = labels.add;
    addButton.setAttribute("aria-label", labels.add);
    addButton.append(createArrow("\u2190"));

    const removeButton = document.createElement("button");
    removeButton.type = "button";
    removeButton.className = "filtered-select-move filtered-select-remove";
    removeButton.title = labels.remove;
    removeButton.setAttribute("aria-label", labels.remove);
    removeButton.append(createArrow("\u2192"));

    actions.append(addButton, removeButton);

    const chosenPanel = document.createElement("div");
    chosenPanel.className = "filtered-select-panel filtered-select-panel-chosen";

    const chosenHeading = document.createElement("label");
    chosenHeading.className = "filtered-select-heading";
    chosenHeading.htmlFor = `${baseId}_chosen`;
    chosenHeading.textContent = labels.chosen;

    const chosenSelect = document.createElement("select");
    chosenSelect.id = `${baseId}_chosen`;
    chosenSelect.className = "filtered-select-list";
    chosenSelect.multiple = true;
    chosenSelect.size = size;
    chosenSelect.disabled = isDisabled;
    if (isRequired && !isDisabled) {
      chosenSelect.setAttribute("aria-required", "true");
    }

    chosenPanel.append(chosenHeading, chosenSelect);

    for (const [name, value] of extraAttributes) {
      availableSelect.setAttribute(name, value);
      chosenSelect.setAttribute(name, value);
    }
    if (hasReadonly) {
      availableSelect.setAttribute("readonly", "");
      chosenSelect.setAttribute("readonly", "");
    }

    const valuesContainer = document.createElement("div");
    valuesContainer.className = "filtered-select-values";
    valuesContainer.hidden = true;

    const originalOptions = Array.from(original.options);
    const availablePool = [];
    const optionOrder = new Map();
    originalOptions.forEach((option, index) => optionOrder.set(option, index));

    for (const option of originalOptions) {
      // Use the server-rendered state rather than the live property: browsers
      // may restore stale form state over the response when navigating back to
      // the same URL, and the live property after enhancement is always false.
      const wasSelected = option.defaultSelected;
      option.selected = false;
      if (wasSelected) {
        chosenSelect.append(option);
      } else {
        availablePool.push(option);
        availableSelect.append(option);
      }
    }

    original.hidden = true;
    original.disabled = true;
    original.removeAttribute("name");
    original.removeAttribute("required");
    original.setAttribute("aria-hidden", "true");
    original.tabIndex = -1;
    original.classList.add("filtered-select-original");

    root.append(chosenPanel, actions, availablePanel, valuesContainer);
    root.classList.add("filtered-select-enhanced");

    const sortAvailablePool = () => {
      availablePool.sort(
        (left, right) => optionOrder.get(left) - optionOrder.get(right),
      );
    };

    const syncSubmittedValues = () => {
      valuesContainer.replaceChildren();
      if (!fieldName || isDisabled) {
        return;
      }
      for (const option of Array.from(chosenSelect.options)) {
        const input = document.createElement("input");
        input.type = "hidden";
        input.name = fieldName;
        input.value = option.value;
        valuesContainer.append(input);
      }
    };

    const updateButtons = () => {
      addButton.disabled =
        isDisabled || availableSelect.selectedOptions.length === 0;
      removeButton.disabled =
        isDisabled || chosenSelect.selectedOptions.length === 0;
    };

    const updateValidity = () => {
      if (!isRequired || isDisabled) {
        return;
      }
      chosenSelect.setCustomValidity(
        chosenSelect.options.length === 0 ? labels.required : "",
      );
    };

    const normalize = (value) => value.toLocaleLowerCase();
    const applyFilter = () => {
      const needle = normalize(filterInput.value.trim());
      const selected = new Set(Array.from(availableSelect.selectedOptions));

      availableSelect.replaceChildren();
      for (const option of availablePool) {
        const label = option.textContent || option.label || "";
        const matches =
          needle === "" ||
          normalize(label).includes(needle) ||
          normalize(option.value).includes(needle);
        if (matches) {
          option.selected = selected.has(option);
          availableSelect.append(option);
        } else {
          option.selected = false;
        }
      }
      updateButtons();
    };

    const moveOptionToChosen = (option) => {
      if (isDisabled) {
        return;
      }
      const index = availablePool.indexOf(option);
      if (index !== -1) {
        availablePool.splice(index, 1);
      }
      option.selected = false;
      chosenSelect.append(option);
      applyFilter();
      syncSubmittedValues();
      updateValidity();
      updateButtons();
    };

    const moveOptionToAvailable = (option) => {
      if (isDisabled) {
        return;
      }
      option.selected = false;
      availablePool.push(option);
      sortAvailablePool();
      applyFilter();
      syncSubmittedValues();
      updateValidity();
      updateButtons();
    };

    addButton.addEventListener("click", () => {
      for (const option of Array.from(availableSelect.selectedOptions)) {
        moveOptionToChosen(option);
      }
    });

    removeButton.addEventListener("click", () => {
      for (const option of Array.from(chosenSelect.selectedOptions)) {
        moveOptionToAvailable(option);
      }
    });

    availableSelect.addEventListener("dblclick", (event) => {
      const option = event.target.closest("option");
      if (option) {
        event.preventDefault();
        moveOptionToChosen(option);
      }
    });

    chosenSelect.addEventListener("dblclick", (event) => {
      const option = event.target.closest("option");
      if (option) {
        event.preventDefault();
        moveOptionToAvailable(option);
      }
    });

    availableSelect.addEventListener("change", updateButtons);
    chosenSelect.addEventListener("change", updateButtons);
    filterInput.addEventListener("input", applyFilter);
    filterInput.addEventListener("keydown", (event) => {
      if (event.key === "Enter") {
        event.preventDefault();
      } else if (event.key === "Escape" && filterInput.value !== "") {
        filterInput.value = "";
        applyFilter();
        event.preventDefault();
      }
    });

    syncSubmittedValues();
    updateValidity();
    updateButtons();
  }

  function initAll(scope) {
    const root = scope && scope.querySelectorAll ? scope : document;
    if (root.matches && root.matches("[data-filtered-select]")) {
      initFilteredSelect(root);
    }
    root.querySelectorAll("[data-filtered-select]").forEach(initFilteredSelect);
  }

  function bootstrap() {
    initAll(document);
  }

  if (!window.__lahakFilteredSelectInit) {
    window.__lahakFilteredSelectInit = bootstrap;
    document.addEventListener("htmx:afterSwap", bootstrap);
    document.addEventListener("htmx:afterSettle", bootstrap);
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", bootstrap, { once: true });
    } else {
      bootstrap();
    }
  } else {
    window.__lahakFilteredSelectInit();
  }
})();
