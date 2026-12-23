import { globalIgnores } from "eslint/config";
import { defineConfigWithVueTs, vueTsConfigs } from "@vue/eslint-config-typescript";
import pluginVue from "eslint-plugin-vue";
import skipFormatting from "@vue/eslint-config-prettier/skip-formatting";

const COMPONENTS_DOC = "see docs/conventions/components.md";
const AGENTS_DOC = "see AGENTS.md";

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
    selector: "CallExpression[callee.property.name='then']",
    message: `async / await instead of .then() (${COMPONENTS_DOC})`,
  },
  {
    selector: "CallExpression[callee.object.name='Object'][callee.property.name='assign']",
    message: `No Object.assign (${COMPONENTS_DOC})`,
  },
  {
    selector: "FunctionDeclaration > Identifier.id[name=/^on[A-Z]/]",
    message: `An event handler is named handleXxx, or after the verb of its action: never onXxx (${AGENTS_DOC})`,
  },
  {
    selector: "VariableDeclarator > Identifier.id[name!=/^([a-z][A-Za-z0-9]*|[A-Z][A-Z0-9_]*)$/]",
    message: `Variables in camelCase, module constants in UPPER_SNAKE_CASE (${AGENTS_DOC})`,
  },
];

// The rules of app/eslint.config.ts that make sense without Naive UI, Pinia or a router
export default defineConfigWithVueTs(
  {
    name: "site/files-to-lint",
    files: ["**/*.{ts,vue}"],
  },
  globalIgnores(["**/dist/**"]),
  pluginVue.configs["flat/essential"],
  vueTsConfigs.recommended,
  {
    name: "site/conventions",
    files: ["src/**/*.{ts,vue}"],
    rules: {
      "vue/block-order": ["error", { order: ["script", "template", "style"] }],
      "vue/block-lang": ["error", { script: { lang: "ts" }, style: { lang: "scss" } }],
      "vue/component-api-style": ["error", ["script-setup"]],
      "vue/component-name-in-template-casing": ["error", "kebab-case"],
      "vue/no-empty-component-block": "error",
      "vue/prefer-use-template-ref": "error",
      "vue/no-unused-refs": "error",
      "vue/no-undef-components": "error",
      "vue/define-props-declaration": ["error", "type-based"],
      "vue/define-props-destructuring": "error",
      "vue/define-emits-declaration": ["error", "type-literal"],
      "vue/attribute-hyphenation": ["error", "always"],
      "vue/prefer-true-attribute-shorthand": "error",
      "vue/v-on-handler-style": ["error", "inline"],
      "vue/no-restricted-static-attribute": [
        "error",
        {
          key: "ref",
          value: "/^(?!.*Ref$)/",
          message: `The name of a template ref ends with Ref: canvasRef (${AGENTS_DOC})`,
        },
      ],
      "no-restricted-syntax": ["error", ...SCRIPT_SYNTAX],
      "no-restricted-imports": [
        "error",
        {
          patterns: [
            { regex: "^@/.*\\.ts$", message: `Import without the .ts extension (${COMPONENTS_DOC})` },
            { regex: "^\\.{1,2}/", message: `Import through the @/ alias (${COMPONENTS_DOC})` },
          ],
        },
      ],
      "no-console": ["error", { allow: ["warn", "error"] }],
      "no-continue": "error",
      "max-depth": ["error", 3],
      "func-style": ["error", "declaration"],
      "@typescript-eslint/consistent-type-definitions": ["error", "interface"],
    },
  },
  skipFormatting
);
