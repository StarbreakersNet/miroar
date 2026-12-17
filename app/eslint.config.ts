import { globalIgnores } from "eslint/config";
import type { Linter } from "eslint";
import { defineConfigWithVueTs, vueTsConfigs } from "@vue/eslint-config-typescript";
import pluginVue from "eslint-plugin-vue";
import pluginOxlint from "eslint-plugin-oxlint";
import skipFormatting from "@vue/eslint-config-prettier/skip-formatting";

const COMPONENTS_DOC = "see docs/conventions/components.md";
const ORGANISATION_DOC = "see docs/conventions/organization.md";
const AGENTS_DOC = "see AGENTS.md";

const NO_TS_EXTENSION = {
  regex: "^@/.*\\.ts$",
  message: `Import without the .ts extension (${COMPONENTS_DOC})`,
};

const NO_RELATIVE_IMPORT = {
  regex: "^\\.{1,2}/",
  message: `Import through the @/ alias (${COMPONENTS_DOC})`,
};

const NAIVE_COMPONENT_IMPORTS = {
  group: ["naive-ui"],
  importNamePattern: "^N[A-Z]",
  allowTypeImports: true,
  message: `Use the h-* wrapper from components/c/, and create it if it does not exist (see docs/conventions/wrappers.md)`,
};

const NAIVE_FEEDBACK_IMPORTS = {
  name: "naive-ui",
  importNames: ["useMessage", "useNotification"],
  message: `Use useAppMessage or useAppNotification from @/composables/ (${ORGANISATION_DOC})`,
};

const VUE_IMPORTS = {
  name: "vue",
  importNames: ["toRefs", "useAttrs", "PropType"],
  message: `toRefs: an object ref instead of the reactive. useAttrs: v-bind="$attrs" in the template. PropType: the type as a parameter, defineProps<…>() or defineModel<…>() (${COMPONENTS_DOC})`,
};

const CLIENT_CORE_IMPORT = {
  name: "@/utils/clientCore",
  message: `The Miroar core is only called from stores: go through a store action (${ORGANISATION_DOC})`,
};

function restrictedImports({
  naiveComponents = false,
  naiveFeedback = true,
  clientCore = true,
} = {}): Linter.RuleEntry {
  return [
    "error",
    {
      paths: [
        VUE_IMPORTS,
        ...(naiveFeedback ? [NAIVE_FEEDBACK_IMPORTS] : []),
        ...(clientCore ? [CLIENT_CORE_IMPORT] : []),
      ],
      patterns: [
        NO_TS_EXTENSION,
        NO_RELATIVE_IMPORT,
        ...(naiveComponents ? [NAIVE_COMPONENT_IMPORTS] : []),
      ],
    },
  ];
}

const SCRIPT_SYNTAX = [
  {
    selector: "ReturnStatement[argument=null]",
    message: `No empty return: write the condition in the positive, with the rest inside the if (${COMPONENTS_DOC})`,
  },
  {
    selector: "Literal[value=/[«»]/], TemplateElement[value.raw=/[«»]/]",
    message: `Straight quotes "…" instead of « … » (${AGENTS_DOC})`,
  },
  {
    selector:
      "CallExpression[callee.name='useTemplateRef'] > Literal[value!=/Ref$/], VariableDeclarator[init.callee.name='useTemplateRef'] > Identifier.id[name!=/Ref$/]",
    message: `Le nom d'une ref de template finit par Ref : formRef (${AGENTS_DOC})`,
  },
  {
    selector:
      "VariableDeclarator[init.callee.name='useLoader'] > Identifier.id[name!=/^[a-z]+ing([A-Z]\\w*)?$/]",
    message: `A loader is named after the running action, in -ing: saving, deleting (${COMPONENTS_DOC})`,
  },
  {
    selector: "VariableDeclarator[id.type='ObjectPattern'][init.callee.name='useLoader']",
    message: `A loader is not destructured: saving.loading (${COMPONENTS_DOC})`,
  },
  {
    selector:
      "ExpressionStatement > CallExpression[callee.property.name='run'][callee.object.name=/^[a-z]+ing([A-Z]\\w*)?$/]",
    message: `Always await run() (${COMPONENTS_DOC})`,
  },
  {
    selector:
      "CallExpression[callee.name='defineEmits'] TSPropertySignature > Literal.key[value=/^update:/], CallExpression[callee.name='emit'] > Literal:first-child[value=/^update:/]",
    message: `defineModel instead of a hand-written update:xxx event (${COMPONENTS_DOC})`,
  },
  {
    selector:
      "CallExpression[callee.name='defineModel'] > ObjectExpression > Property[key.name='type']",
    message: `The type as a parameter: defineModel<boolean>("show", { required: true }) (${COMPONENTS_DOC})`,
  },
  {
    selector:
      "VariableDeclarator[init.callee.name='defineStore'] > Identifier.id[name!=/^use[A-Z][A-Za-z]*Store$/]",
    message: `A store is named useXxxStore (${AGENTS_DOC})`,
  },
  {
    selector: "CallExpression[callee.property.name='then']",
    message: `async / await instead of .then() (${COMPONENTS_DOC})`,
  },
  {
    selector: "CallExpression[callee.object.name='Object'][callee.property.name='assign']",
    message: `No Object.assign: a reactive is changed field by field, otherwise it is an object ref (${COMPONENTS_DOC})`,
  },
  // Selectors rather than @typescript-eslint/naming-convention, which would switch ESLint to type-aware
  // analysis: slower, and it also ignores the /* @vue-ignore */ of the wrappers
  {
    selector:
      "TSInterfaceDeclaration > Identifier.id[name!=/^[A-Z][A-Za-z0-9]*$/], TSTypeAliasDeclaration > Identifier.id[name!=/^[A-Z][A-Za-z0-9]*$/]",
    message: `Types and interfaces in PascalCase (${AGENTS_DOC})`,
  },
  {
    selector: "FunctionDeclaration > Identifier.id[name!=/^[a-z][A-Za-z0-9]*$/]",
    message: `Functions in camelCase (${AGENTS_DOC})`,
  },
  {
    selector: "FunctionDeclaration > Identifier.id[name=/^on[A-Z]/]",
    message: `An event handler is named handleXxx, or after the verb of its action (addLink): never onXxx (${AGENTS_DOC})`,
  },
  {
    selector: "VariableDeclarator > Identifier.id[name!=/^([a-z][A-Za-z0-9]*|[A-Z][A-Z0-9_]*)$/]",
    message: `Variables in camelCase, module constants in UPPER_SNAKE_CASE (${AGENTS_DOC})`,
  },
];

const TEMPLATE_SYNTAX = [
  {
    selector: "Identifier[name='$router']",
    message: `No $router in the template: navigate from a script function (${COMPONENTS_DOC})`,
  },
  {
    selector: "Identifier[name='$emit']",
    message: `Emit with the emit constant, not $emit (${COMPONENTS_DOC})`,
  },
  {
    selector: "ConditionalExpression ConditionalExpression",
    message: `No nested ternary in the template: use a computed or a function (${COMPONENTS_DOC})`,
  },
  {
    selector: "VText[value=/[«»]/], VLiteral[value=/[«»]/]",
    message: `Straight quotes "…" instead of « … » (${AGENTS_DOC})`,
  },
];

export default defineConfigWithVueTs(
  {
    name: "app/files-to-lint",
    files: ["**/*.{ts,mts,tsx,vue}"],
  },

  globalIgnores(["**/dist/**", "src-tauri/**"]),

  pluginVue.configs["flat/essential"],
  vueTsConfigs.recommended,
  ...pluginOxlint.configs["flat/recommended"],

  // Rules from docs/conventions/, after oxlint, which turns off the ESLint rules it already checks
  {
    name: "app/conventions",
    files: ["src/**/*.{ts,vue}"],
    rules: {
      "vue/block-order": ["error", { order: ["script", "template", "style"] }],
      "vue/block-lang": ["error", { script: { lang: "ts" }, style: { lang: "scss" } }],
      "vue/define-macros-order": [
        "error",
        {
          order: ["defineOptions", "defineModel", "defineProps", "defineEmits", "defineSlots"],
          defineExposeLast: true,
        },
      ],
      "vue/component-api-style": ["error", ["script-setup"]],
      "vue/component-name-in-template-casing": ["error", "kebab-case"],
      "vue/no-empty-component-block": "error",
      "vue/require-macro-variable-name": "error",
      "vue/prefer-use-template-ref": "error",
      "vue/no-unused-refs": "error",
      "vue/define-props-declaration": ["error", "type-based"],
      "vue/define-props-destructuring": "error",
      "vue/define-emits-declaration": ["error", "type-literal"],
      "vue/custom-event-name-casing": ["error", "camelCase"],
      "vue/v-on-event-hyphenation": ["error", "always", { autofix: true }],
      "vue/attribute-hyphenation": ["error", "always"],
      "vue/prefer-true-attribute-shorthand": "error",
      "vue/v-on-handler-style": ["error", "inline"],
      "vue/no-restricted-static-attribute": [
        "error",
        {
          key: "ref",
          value: "/^(?!.*Ref$)/",
          message: `Le nom d'une ref de template finit par Ref : formRef (${AGENTS_DOC})`,
        },
      ],
      "vue/no-restricted-syntax": ["error", ...TEMPLATE_SYNTAX],
      "no-restricted-syntax": ["error", ...SCRIPT_SYNTAX],
      "no-restricted-imports": restrictedImports(),
      "no-warning-comments": ["error", { terms: ["«", "»"], location: "anywhere" }],
      "no-console": ["error", { allow: ["warn", "error"] }],
      "no-continue": "error",
      "no-fallthrough": "error",
      "max-depth": ["error", 3],
      "func-style": ["error", "declaration"],
      "@typescript-eslint/consistent-type-definitions": ["error", "interface"],
    },
  },

  // App.vue keeps the Naive UI providers (n-config-provider…)
  {
    name: "app/wrappers-only",
    files: ["src/**/*.vue"],
    ignores: ["src/components/c/**", "src/App.vue"],
    rules: {
      "vue/no-undef-components": [
        "error",
        // Global components that do not come from Naive UI
        { ignorePatterns: ["^router-(view|link)$", "^i18n-t$"] },
      ],
      "no-restricted-imports": restrictedImports({ naiveComponents: true }),
    },
  },

  // AppLayout sits under the message and notification providers: it hands their API to the composables
  {
    name: "app/feedback-providers",
    files: ["src/AppLayout.vue"],
    rules: {
      "no-restricted-imports": restrictedImports({ naiveComponents: true, naiveFeedback: false }),
    },
  },

  {
    name: "app/stores",
    files: ["src/stores/**/*.ts"],
    rules: {
      "no-restricted-imports": restrictedImports({ clientCore: false }),
    },
  },

  {
    name: "app/models",
    files: ["src/models/**/*.ts"],
    rules: {
      "no-restricted-syntax": [
        "error",
        ...SCRIPT_SYNTAX,
        {
          selector:
            "ExportNamedDeclaration > VariableDeclaration > VariableDeclarator > Identifier.id[name!=/^[A-Z][A-Z0-9_]*$/]",
          message: `Constants in models/ in UPPER_SNAKE_CASE: MENU_ITEMS (${ORGANISATION_DOC})`,
        },
        {
          selector: "Program > FunctionDeclaration, ExportNamedDeclaration > FunctionDeclaration",
          message: `No function in models/: it goes in utils/ (${ORGANISATION_DOC})`,
        },
      ],
    },
  },

  skipFormatting
);
