import assert from "node:assert/strict"
import fs from "node:fs"

// Deliberately select reviewed operations. Never ship the full workspace schema.
export function partner() {
  const api = JSON.parse(
    fs.readFileSync(new URL("../../api/openapi.json", import.meta.url), "utf8")
  )
  const paths = {},
    schemas = {}
  for (const [scope, list] of Object.entries({
    "catalog:read": [
      "products",
      "products/{product}",
      "categories",
      "lots/{code}",
      "pages/home",
    ],
    "checkout:write": [
      "shipping-options",
      "orders",
      "orders/{order}",
      "orders/{order}/payment",
    ],
  })) {
    for (const name of list) {
      const path = "/storefront/" + name
      const verb = ["orders", "orders/{order}/payment"].includes(name)
        ? "post"
        : "get"
      const op = api.paths[path][verb]
      assert.deepEqual(op.security, [{ app_key: [] }])
      if (name === "pages/home") {
        assert(op.responses["403"].description.includes("catalog scope"))
        op.responses["403"].description = "Key lacks catalog:read"
        op.responses["401"].description = "Missing or invalid app key"
      } else assert(op.responses["403"].description.includes(scope))
      op["x-sayla-scope"] = scope
      if (name === "shipping-options")
        op.parameters.find((p) => p.name === "country").required = true
      if (name === "orders")
        op.description =
          "Reserves stock. Use a unique Idempotency-Key per order and reuse it only for the identical request."
      paths[path] = { [verb]: op }
    }
  }
  function collect(obj) {
    if (!obj || typeof obj !== "object") return
    if (obj.$ref) {
      const id = obj.$ref.match(/^#\/components\/schemas\/(\w+)$/)?.[1]
      assert(id && api.components.schemas[id], obj.$ref)
      if (!Object.hasOwn(schemas, id)) {
        schemas[id] = api.components.schemas[id]
        collect(schemas[id])
      }
    }
    for (const value of Object.values(obj)) collect(value)
  }
  collect(paths)
  // Align the shared Office DTO with storefront-only validation in orders/dto.rs.
  const { CheckoutRequest, CustomerRequest, LineRequest, StorefrontProduct } =
    schemas
  CheckoutRequest.required = ["customer", "lines"]
  CheckoutRequest.properties.customer = {
    $ref: "#/components/schemas/CustomerRequest",
  }
  CustomerRequest.anyOf = ["shipping_address", "billing_address"].map(
    (key) => ({
      required: [key],
      properties: {
        [key]: {
          type: "object",
          required: ["country"],
          properties: { country: { type: "string", pattern: "^[A-Za-z]{2}$" } },
        },
      },
    })
  )
  LineRequest.properties = Object.fromEntries(
    ["product_id", "product_variant_id", "quantity"].map((k) => [
      k,
      LineRequest.properties[k],
    ])
  )
  LineRequest.additionalProperties = false
  LineRequest.properties.quantity = {
    description: "0.01 to 1000, up to two decimal places.",
    oneOf: [
      { type: "number", minimum: 0.01, maximum: 1000, multipleOf: 0.01 },
      {
        type: "string",
        pattern:
          "^(?:1000(?:[.]0{1,2})?|[1-9][0-9]{0,2}(?:[.][0-9]{1,2})?|0[.](?:[1-9][0-9]?|0[1-9]))$",
      },
    ],
    example: "1",
  }
  LineRequest.description = "One storefront order line at the catalog price."
  StorefrontProduct.properties.available_stock.description =
    "Available quantity as decimal text, or null for untracked products."
  const spec = {
    openapi: api.openapi,
    info: {
      title: "Sayla Storefront",
      version: api.info.version,
      description:
        "Partner API. A server-side bearer key selects one workspace. See x-sayla-scope for each operation.",
    },
    servers: [{ url: "https://api.genesy.app/v1" }],
    paths,
    components: {
      securitySchemes: {
        app_key: {
          type: "http",
          scheme: "bearer",
          description:
            "Partner app key from the workspace owner or administrator.",
        },
      },
      schemas,
    },
  }
  const json = JSON.stringify(spec, null, 2)
  assert(
    !/\/workspace\/|\/assistant\/|\/till\/|\/preview|gsk_|\/storefront\/shops\//.test(
      json
    )
  )
  return json + "\n"
}
