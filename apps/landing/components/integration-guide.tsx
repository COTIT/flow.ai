import { Code } from "./code"
import type { Lang } from "@/lib/site"
import { ArrowDownToLine, ArrowUpRight } from "lucide-react"

export function IntegrationGuide({ lang, flow }: { lang: Lang; flow: string }) {
  const l = (en: string, nl: string, sw: string) => ({ en, nl, sw })[lang]
  const contents = [
    ["start", l("First request", "Eerste verzoek", "Ombi la kwanza")],
    ["catalog", l("Catalog", "Catalogus", "Katalogi")],
    ["checkout", l("Checkout", "Afrekenen", "Malipo")],
    [
      "events",
      l("Webhooks & errors", "Webhooks en fouten", "Webhooks na hitilafu"),
    ],
    ["access", l("Public access", "Openbare toegang", "Ufikiaji wa umma")],
    ["agents", l("Your own agent", "Je eigen agent", "Wakala wako")],
    ["mcp", "MCP · ChatGPT & Claude"],
  ] as const
  const mcpSteps = {
    chatgpt: [
      l(
        "An administrator opens Settings → Apps and adds a custom app with the server URL https://office.genesy.app/api/mcp.",
        "Een beheerder opent Instellingen → Apps en voegt een aangepaste app toe met de server-URL https://office.genesy.app/api/mcp.",
        "Msimamizi afungue Mipangilio → Apps na aongeze programu maalumu yenye anwani ya seva https://office.genesy.app/api/mcp."
      ),
      l(
        "Choose OAuth. Enter the client ID sayla-chatgpt and the client secret you received from Sayla. The redirect URL is https://chatgpt.com/connector_platform_oauth_redirect.",
        "Kies OAuth. Vul de client-ID sayla-chatgpt in en het clientgeheim dat je van Sayla hebt gekregen. De redirect-URL is https://chatgpt.com/connector_platform_oauth_redirect.",
        "Chagua OAuth. Weka kitambulisho cha mteja wa OAuth (client ID) sayla-chatgpt na siri ya mteja wa OAuth (client secret) uliyopewa na Sayla. Anwani ya kurudi ni https://chatgpt.com/connector_platform_oauth_redirect."
      ),
      l(
        "Share the app with a small pilot group first. Each person connects with their own Office sign-in and chooses Allow access.",
        "Deel de app eerst met een kleine testgroep. Iedereen koppelt met de eigen Office-aanmelding en kiest Toestaan.",
        "Shiriki programu kwanza na kikundi kidogo cha majaribio. Kila mtu aunganishe kwa akaunti yake ya Office na achague Ruhusu."
      ),
      l(
        "In a chat, type @Sayla and your request. After a Sayla update, refresh the app in its settings page to load new actions.",
        "Typ in een chat @Sayla en je vraag. Vernieuw na een update van Sayla de app op de instellingenpagina om nieuwe acties te laden.",
        "Kwenye gumzo, andika @Sayla na ombi lako. Baada ya sasisho la Sayla, onyesha upya programu kwenye ukurasa wa mipangilio ili kupata vitendo vipya."
      ),
    ],
    claude: [
      l(
        "An owner opens Settings → Connectors, chooses Add custom connector and enters https://office.genesy.app/api/mcp.",
        "Een eigenaar opent Settings → Connectors, kiest Add custom connector en vult https://office.genesy.app/api/mcp in.",
        "Mmiliki afungue Settings → Connectors, achague Add custom connector na aweke https://office.genesy.app/api/mcp."
      ),
      l(
        "Under advanced settings, enter the client ID sayla-claude and the client secret you received from Sayla. The callback is https://claude.ai/api/mcp/auth_callback.",
        "Vul bij de geavanceerde instellingen de client-ID sayla-claude in en het clientgeheim dat je van Sayla hebt gekregen. De callback is https://claude.ai/api/mcp/auth_callback.",
        "Kwenye mipangilio ya kina, weka kitambulisho cha mteja wa OAuth (client ID) sayla-claude na siri ya mteja wa OAuth (client secret) uliyopewa na Sayla. Anwani ya kurudi ni https://claude.ai/api/mcp/auth_callback."
      ),
      l(
        "Each person chooses Connect, signs in to Office and chooses Allow access. Access renews for up to seven days.",
        "Iedereen kiest Connect, meldt zich aan bij Office en kiest Toestaan. De toegang wordt tot zeven dagen verlengd.",
        "Kila mtu achague Connect, aingie Office na achague Ruhusu. Ufikiaji huendelea hadi siku saba."
      ),
      l(
        "Ask in a chat, or pick a Sayla starter such as Get product from the + menu.",
        "Stel je vraag in een chat of kies in het +-menu een Sayla-starter zoals Get product.",
        "Uliza kwenye gumzo, au chagua kianzio cha Sayla kama Get product kwenye menyu ya +."
      ),
    ],
  }
  const mcpAreas = [
    [
      l("Products", "Producten", "Bidhaa"),
      l(
        "@Sayla list products in the Jackets category",
        "@Sayla toon producten in de categorie Jassen",
        "@Sayla orodhesha bidhaa za kundi la Makoti"
      ),
      "list_products · get_product · list_categories",
    ],
    [
      l("Sales", "Verkoop", "Mauzo"),
      l(
        "@Sayla compare sales this month with last month",
        "@Sayla vergelijk de omzet van deze maand met vorige maand",
        "@Sayla linganisha mauzo ya mwezi huu na mwezi uliopita"
      ),
      "list_orders · get_order_status · sales_summary · sales_daily · sales_compare · top_products",
    ],
    [
      l("Stock", "Voorraad", "Akiba"),
      l(
        "@Sayla list negative stock",
        "@Sayla toon negatieve voorraad",
        "@Sayla orodhesha akiba iliyo chini ya sifuri"
      ),
      "check_stock · list_negative_stock · stock_movements · list_purchase_orders · get_purchase_order",
    ],
    [
      l("Customers", "Klanten", "Wateja"),
      l(
        "@Sayla list unpaid invoices due before today",
        "@Sayla toon onbetaalde facturen met een vervaldatum vóór vandaag",
        "@Sayla orodhesha ankara zisizolipwa zilizopaswa kulipwa kabla ya leo"
      ),
      "search_customers · top_customers · list_invoices · get_invoice",
    ],
    [
      l("Shipping", "Verzending", "Usafirishaji"),
      l(
        "@Sayla list shipments for order ORD-1042",
        "@Sayla toon zendingen van bestelling ORD-1042",
        "@Sayla orodhesha usafirishaji wa oda ORD-1042"
      ),
      "list_order_shipments · list_sales_returns",
    ],
    [
      l("Drafts", "Concepten", "Rasimu"),
      l(
        "@Sayla prepare an order draft with 2 olive jackets for Acme",
        "@Sayla maak een bestelconcept met 2 olijfgroene jassen voor Acme",
        "@Sayla andaa rasimu ya oda ya makoti 2 ya kijani kwa Acme"
      ),
      "prepare_order_draft · prepare_customer_draft",
    ],
  ] as const
  const mcpFixes = [
    [
      l("Sign-in loop", "Aanmelden blijft terugkomen", "Kuingia kunajirudia"),
      l(
        "Your Office session ended or the connection expired. Sign in to Office, then reconnect the app.",
        "Je Office-sessie is beëindigd of de koppeling is verlopen. Meld je aan bij Office en koppel de app opnieuw.",
        "Kipindi chako cha Office kimeisha au muunganisho umeisha muda. Ingia Office kisha unganisha programu upya."
      ),
    ],
    [
      l("Action missing", "Actie ontbreekt", "Kitendo hakipo"),
      l(
        "You lack the Office permission for it, or the app shows an old list. Ask an administrator for the permission, then refresh the app.",
        "Je mist het Office-recht ervoor of de app toont een oude lijst. Vraag een beheerder om het recht en vernieuw daarna de app.",
        "Huna ruhusa yake ya Office, au programu inaonyesha orodha ya zamani. Mwombe msimamizi ruhusa kisha onyesha upya programu."
      ),
    ],
    [
      l("Link expired", "Link verlopen", "Kiungo kimeisha muda"),
      l(
        "Review links work once, for 10 minutes, in the workspace they were made for. Ask the assistant to prepare the draft again.",
        "Controlelinks werken één keer, 10 minuten lang, in de werkruimte waarvoor ze zijn gemaakt. Vraag de assistent het concept opnieuw voor te bereiden.",
        "Viungo vya ukaguzi hufanya kazi mara moja, kwa dakika 10, katika eneo la kazi vilipoundwa. Mwombe msaidizi aandae rasimu tena."
      ),
    ],
    [
      l("Too many requests", "Te veel verzoeken", "Maombi mengi mno"),
      l(
        "The limit is 60 requests per minute per connection. Wait a minute and ask again.",
        "De limiet is 60 verzoeken per minuut per koppeling. Wacht een minuut en probeer het opnieuw.",
        "Kikomo ni maombi 60 kwa dakika kwa kila muunganisho. Subiri dakika moja kisha uliza tena."
      ),
    ],
    [
      l("Wrong workspace", "Verkeerde werkruimte", "Eneo la kazi si sahihi"),
      l(
        "A connection belongs to one workspace. Switch workspace in Office, then connect again for the other one.",
        "Een koppeling hoort bij één werkruimte. Wissel in Office van werkruimte en koppel opnieuw voor de andere.",
        "Muunganisho ni wa eneo moja la kazi. Badilisha eneo la kazi katika Office kisha unganisha tena kwa lingine."
      ),
    ],
  ] as const
  const catalog = [
    [
      "GET",
      "products",
      l(
        "List sellable products. Filter by category UUID using category.",
        "Vraag verkoopbare artikelen op. Filter met de categorie-UUID in category.",
        "Orodhesha bidhaa za kuuza. Weka UUID ya aina ya bidhaa kwenye category."
      ),
    ],
    [
      "GET",
      "products/{product}",
      l(
        "Use the product UUID to get its variants, prices and images.",
        "Gebruik de product-UUID voor varianten, prijzen en afbeeldingen.",
        "Tumia UUID ya bidhaa kupata aina zake, bei na picha."
      ),
    ],
    [
      "GET",
      "categories",
      l(
        "Up to 500 categories containing sellable products.",
        "Maximaal 500 categorieën met verkoopbare producten.",
        "Hadi makundi 500 yenye bidhaa za kuuza."
      ),
    ],
    [
      "GET",
      "lots/{code}",
      l(
        "Look up the published batch using passport.public_code.",
        "Zoek de gepubliceerde partij op via passport.public_code.",
        "Tafuta taarifa za kundi lililochapishwa kwa passport.public_code."
      ),
    ],
    [
      "GET",
      "pages/home",
      l(
        "Get the published home page. The result can be null.",
        "Haal de gepubliceerde startpagina op. Het resultaat kan null zijn.",
        "Pata ukurasa mkuu uliochapishwa. Jibu linaweza kuwa null."
      ),
    ],
  ]
  const checkout = [
    [
      "GET",
      "shipping-options",
      l(
        "Supply a two-letter destination, e.g. ?country=NL. An empty list means no shipping option is available.",
        "Geef een landcode mee, zoals ?country=NL. Een lege lijst betekent dat er geen verzendoptie is.",
        "Weka msimbo wa nchi, kama ?country=NL. Orodha tupu ina maana hakuna njia ya usafirishaji."
      ),
    ],
    [
      "POST",
      "orders",
      l(
        "Create a real web order. HTTP 201 holds stock until payment or expires_at.",
        "Maak een echte webbestelling. HTTP 201 reserveert voorraad tot betaling of expires_at.",
        "Unda oda halisi mtandaoni. HTTP 201 huhifadhi bidhaa hadi malipo au expires_at."
      ),
    ],
    [
      "GET",
      "orders/{order}",
      l(
        "Use the order UUID to read status, totals and tracking. Check the shopper owns the order in your app before returning details.",
        "Lees status, totalen en tracking via de order-UUID. Controleer eerst of de bestelling bij de klant hoort.",
        "Tumia UUID ya oda kupata hali, jumla na usafirishaji. Hakiki umiliki wa oda kabla ya kutoa taarifa."
      ),
    ],
    [
      "POST",
      "orders/{order}/payment",
      l(
        "Start or resume payment with an HTTPS redirect_url. Redirect only if data.checkout_url has a value.",
        "Start of hervat de betaling met een HTTPS-redirect_url. Stuur alleen door als data.checkout_url is ingevuld.",
        "Anza au endeleza malipo kwa redirect_url ya HTTPS. Mpeleke mteja kwenye data.checkout_url ikiwa ipo."
      ),
    ],
  ]
  function routes(items: string[][], scope: string) {
    return (
      <>
        <code className="scope">{scope}</code>
        <ul className="endpoints">
          {items.map(([verb, path, body]) => (
            <li
              key={path}
              data-scope={scope}
              data-endpoint={verb + " /storefront/" + path}
            >
              <div>
                <b>{verb}</b>
                <code>/storefront/{path}</code>
              </div>
              <p>{body}</p>
            </li>
          ))}
        </ul>
      </>
    )
  }
  return (
    <div className="integration">
      <nav
        aria-label={l(
          "Integration guide",
          "Integratiegids",
          "Mwongozo wa kuunganisha"
        )}
      >
        {contents.map(([id, text], i) => (
          <a key={id} href={"#" + id}>
            <span>0{i + 1}</span>
            {text}
          </a>
        ))}
        <a
          className="download-spec"
          href="/sayla-storefront.json"
          download="sayla-storefront.json"
        >
          <ArrowDownToLine />
          OpenAPI 3.1 · JSON
        </a>
      </nav>
      <div>
        <section id="start">
          <h2>{contents[0][1]}</h2>
          <p>
            {l(
              "REST connects your server to one workspace. Ask its owner or administrator to open Office → Settings → App keys, create a Partner key and select Read catalogue. Add checkout access only if your app handles orders.",
              "REST koppelt je server aan één werkruimte. Laat de eigenaar of beheerder in Office via Instellingen → App-sleutels een partnersleutel met leestoegang tot de catalogus maken. Geef alleen bestelrechten als je app bestellingen verwerkt.",
              "REST huunganisha seva yako na eneo moja la kazi. Mwombe mmiliki au msimamizi afungue Office → Mipangilio → Funguo za programu na aunde ufunguo wa mshirika wa kusoma katalogi. Ruhusu oda ikiwa tu programu inazishughulikia."
            )}
          </p>
          <p>
            {l(
              "Save the key when it appears. Store it as SAYLA_APP_KEY in your server’s secret manager. Keep keys out of browser code, prompts and logs. Rotate by issuing a replacement, testing it and revoking the old key.",
              "Sla de sleutel direct op als SAYLA_APP_KEY in de geheimenopslag van je server. Houd sleutels buiten browsercode, prompts en logs. Test de vervangende sleutel voordat je de oude intrekt.",
              "Hifadhi ufunguo unapoonyeshwa kama SAYLA_APP_KEY kwenye hifadhi ya siri ya seva. Usiweke funguo kwenye kivinjari, mazungumzo au kumbukumbu. Jaribu ufunguo mpya kabla ya kubatilisha wa zamani."
            )}
          </p>
          <Code
            lang={lang}
            label="cURL · GET"
          >{`curl --fail-with-body --silent --show-error \\
  -H "Authorization: Bearer \${SAYLA_APP_KEY:?}" \\
  -H "Accept: application/json" \\
  "https://api.genesy.app/v1/storefront/products?page=1&page_size=2"`}</Code>
          <Code
            lang={lang}
            label={l(
              "200 · Empty catalog",
              "200 · Lege catalogus",
              "200 · Katalogi tupu"
            )}
          >{`{
  "data": [],
  "meta": {
    "current_page": 1, "last_page": 1, "per_page": 2,
    "from": null, "to": null, "total": 0
  }
}`}</Code>
          <p>
            {l(
              "Start at page 1. Increment page while meta.current_page is below meta.last_page. The default page_size is 50, with a maximum of 100.",
              "Begin bij pagina 1. Verhoog page zolang meta.current_page kleiner is dan meta.last_page. De standaardwaarde voor page_size is 50, het maximum is 100.",
              "Anza ukurasa wa 1. Ongeza page wakati meta.current_page ni ndogo kuliko meta.last_page. Kwa kawaida page_size ni 50, hadi 100."
            )}
          </p>
        </section>
        <section id="catalog">
          <h2>{contents[1][1]}</h2>
          <p>
            {l(
              "All paths below use this base URL.",
              "Alle paden hieronder gebruiken deze basis-URL.",
              "Njia zote hapa chini zinatumia anwani hii ya msingi."
            )}{" "}
            <code>https://api.genesy.app/v1</code>
          </p>
          {routes(catalog, "catalog:read")}
          <p>
            {l(
              "Prices use minor units. With currency_decimals of 2, price_gross of 1250 means 12.50 including tax. Stock is per product. A null available_stock means untracked. Refresh signed images before expires_at.",
              "Prijzen staan in de kleinste munteenheid. Bij currency_decimals 2 betekent price_gross 1250 een bedrag van 12,50 inclusief btw. Voorraad geldt per product. Bij available_stock null wordt de voorraad niet bijgehouden. Vernieuw afbeeldingen voor expires_at.",
              "Bei ziko katika vipande vidogo vya sarafu. Ikiwa currency_decimals ni 2, price_gross ya 1250 ni 12.50 pamoja na kodi. Akiba huhesabiwa kwa bidhaa. Ikiwa available_stock ni null, kiasi hakifuatiliwi. Pakua picha upya kabla ya expires_at."
            )}
          </p>
        </section>
        <section id="checkout">
          <h2>{contents[2][1]}</h2>
          <p>
            {l(
              "All four operations require checkout access, including both reads. Ask the customer to confirm the cart and delivery details before creating an order. Keep drafts in your app.",
              "Alle vier verzoeken vereisen bestelrechten, ook de twee leesacties. Laat de klant de winkelwagen en bezorging bevestigen voordat je bestelt. Bewaar concepten in je eigen app.",
              "Njia zote nne zinahitaji ruhusa ya oda hata kwa kusoma. Mteja athibitishe kikapu na usafirishaji kabla ya kuunda oda. Weka rasimu kwenye programu yako."
            )}
          </p>
          {routes(checkout, "checkout:write")}
          <h3>
            {l(
              "Order request body",
              "Inhoud van het bestelverzoek",
              "Taarifa za oda"
            )}
          </h3>
          <p>
            {l(
              "Use the same bearer header and Content-Type: application/json. Replace the sample ID. Supply 1–50 lines, each with a quantity of 0.01–1000 and at most two decimal places. Add product_variant_id for a selected variant. Sayla calculates prices.",
              "Gebruik dezelfde bearer-header en Content-Type: application/json. Vervang de voorbeeld-ID. Stuur 1–50 regels met aantallen van 0,01 tot 1000 en maximaal twee decimalen. Stuur product_variant_id mee voor een variant. Sayla berekent de prijs.",
              "Tumia kichwa kilekile cha bearer na Content-Type: application/json. Badilisha kitambulisho cha mfano. Weka mistari 1–50 yenye kiasi cha 0.01–1000 hadi nafasi mbili za desimali. Ongeza product_variant_id kwa aina uliyochagua. Sayla hukokotoa bei."
            )}
          </p>
          <Code lang={lang} label="POST · /storefront/orders">{`{
  "customer": {
    "name": "Sam Example",
    "email": "sam@example.com",
    "shipping_address": { "country": "NL" }
  },
  "lines": [{
    "product_id": "00000000-0000-4000-8000-000000000001",
    "quantity": "1"
  }]
}`}</Code>
          <p>
            {l(
              "Include a name, email and country in the shipping or billing address. Shipping takes precedence. Set shipment_method_id for the selected delivery option. Send a unique Idempotency-Key header per order. A retry within a day must use the same key, credentials and identical body.",
              "Stuur naam, e-mail en land in het bezorg- of factuuradres mee. Het bezorgadres gaat voor. Gebruik shipment_method_id voor de gekozen verzendoptie. Stuur per bestelling een unieke Idempotency-Key. Herhaal binnen één dag met dezelfde sleutel, toegangsgegevens en inhoud.",
              "Weka jina, barua pepe na nchi ya usafirishaji au malipo. Anwani ya usafirishaji hupewa kipaumbele. Tumia shipment_method_id kwa usafirishaji uliochagua. Weka Idempotency-Key ya kipekee kwa kila oda. Ukirudia ndani ya siku moja tumia ufunguo, utambulisho na ujumbe uleule."
            )}
          </p>
          <Code lang={lang} label="POST · /storefront/orders/{order}/payment">
            {'{ "redirect_url": "https://shop.example.com/thanks" }'}
          </Code>
          <p>
            {l(
              "After the return or a timeout, read the order again and check its payment status. A redirect alone cannot confirm a sale. Order totals use decimals for currency precision.",
              "Lees de bestelling na terugkeer of een time-out opnieuw en controleer de betaalstatus. De doorverwijzing bevestigt de betaling niet. Gebruik decimals voor het aantal decimalen van de totalen.",
              "Baada ya kurudi au muda kuisha, soma oda tena uhakiki hali ya malipo. Kurudi pekee hakuthibitishi malipo. Tumia decimals kutafsiri jumla ya fedha."
            )}
          </p>
        </section>
        <section id="events">
          <h2>{contents[3][1]}</h2>
          <p>
            {l(
              "Ask an administrator to register your HTTPS listener for the events you need. Keep the one-time signing secret separate from your app key. Verify the Standard Webhooks signature on the raw body, check timestamp freshness, deduplicate by webhook-id and return 2xx after accepting the event. Delivery can repeat. Re-read the order for payment confirmation.",
              "Laat een beheerder je HTTPS-ontvanger registreren voor de gewenste gebeurtenissen. Bewaar het eenmalig getoonde ondertekeningsgeheim apart van je app-sleutel. Controleer de Standard Webhooks-handtekening op de onbewerkte inhoud en de tijdstempel. Ontdubbel op webhook-id en antwoord na acceptatie met 2xx. Controleer de betaling opnieuw via de bestelling.",
              "Mwombe msimamizi asajili anwani ya HTTPS kwa matukio unayohitaji. Hifadhi siri ya kusaini kando na ufunguo wa programu. Hakiki sahihi ya Standard Webhooks kwa ujumbe asili na uhakiki muda. Ondoa marudio kwa webhook-id, kisha jibu 2xx baada ya kukubali tukio. Soma oda tena kuthibitisha malipo."
            )}
          </p>
          <details>
            <summary>
              {l("Event names", "Gebeurtenissen", "Majina ya matukio")}
            </summary>
            <ul>
              {[
                "product.changed",
                "stock.changed",
                "order.created",
                "shipment.label_purchased",
                "shipment.delivered",
                "lot.created",
                "lot.status_changed",
                "passport.published",
                "supply.corrected",
                "supply.source_status_changed",
                "sale.attributed",
              ].map((event) => (
                <li key={event}>
                  <code>{event}</code>
                </li>
              ))}
            </ul>
          </details>
          <h3>
            {l("Recover from errors", "Fouten oplossen", "Kutatua hitilafu")}
          </h3>
          <p>
            {l(
              "Check the status code, message and any field errors in errors. Never log secrets or customer details.",
              "Lees de statuscode, message en eventuele veldfouten in errors. Houd geheimen en klantgegevens buiten logs.",
              "Soma msimbo wa hali, message na makosa ya kila sehemu kwenye errors. Usirekodi siri au taarifa za wateja."
            )}
          </p>
          <dl>
            {[
              [
                "401 / 403",
                l(
                  "Check the key, then its scope.",
                  "Controleer de sleutel en de rechten.",
                  "Hakiki ufunguo na ruhusa zake."
                ),
              ],
              [
                "404",
                l(
                  "Check the ID and visibility in this workspace.",
                  "Controleer de ID en zichtbaarheid in deze werkruimte.",
                  "Hakiki kitambulisho na upatikanaji katika eneo hili la kazi."
                ),
              ],
              [
                "408 / 413",
                l(
                  "Check timeouts and request size.",
                  "Controleer de time-out en de grootte van het verzoek.",
                  "Kagua muda na ukubwa wa ombi."
                ),
              ],
              [
                "409 / 422",
                l(
                  "Refresh order state. Correct fields or check for a reused idempotency key.",
                  "Lees de bestelstatus opnieuw. Corrigeer velden of controleer de hergebruikte idempotentiesleutel.",
                  "Soma hali ya oda tena. Sahihisha taarifa au hakiki Idempotency-Key iliyotumika."
                ),
              ],
              [
                "429 / 5xx",
                l(
                  "Respect Retry-After in seconds. Limit retries and increase delays for reads. Check existing holds and reconcile writes before trying again.",
                  "Volg Retry-After in seconden. Herhaal leesacties beperkt met oplopende wachttijd. Controleer reserveringen en eerdere wijzigingen vóór een nieuwe poging.",
                  "Fuata Retry-After kwa sekunde. Punguza majaribio na ongeza muda kati ya maombi ya kusoma. Hakiki bidhaa zilizohifadhiwa na mabadiliko kabla ya kurudia."
                ),
              ],
            ].map(([status, body]) => (
              <div key={status}>
                <dt>{status}</dt>
                <dd>{body}</dd>
              </div>
            ))}
          </dl>
        </section>
        <section id="access">
          <h2>{contents[4][1]}</h2>
          <p>
            {l(
              "For shoppers, share the published Shop link or a public lot QR link. GET /v1/public/lots/{code} returns a published lot without an app key. Hosted Shop uses its own connection for browsing and checkout. Keep order links private and exclude them from search results.",
              "Deel met klanten de gepubliceerde Shop-link of een openbare QR-link. GET /v1/public/lots/{code} geeft een gepubliceerde partij zonder app-sleutel. Shop gebruikt een eigen koppeling voor winkelen en betalen. Houd bestellinks privé en buiten zoekresultaten.",
              "Wape wateja kiungo cha Shop kilichochapishwa au QR ya umma. GET /v1/public/lots/{code} hutoa taarifa za kundi lililochapishwa bila ufunguo wa programu. Shop ina muunganisho wake wa kuvinjari na kulipa. Viungo vya oda viwe vya faragha na visionekane kwenye utafutaji."
            )}
          </p>
          <p>
            {l(
              "Partner operations require server authentication. Private design previews additionally require a valid preview token in the body of POST /v1/storefront/preview. Never put it in a URL or cache its response publicly. Staff records, Till sign-in, administration and internal agent tools are outside the partner contract.",
              "Partnerverzoeken vereisen serverauthenticatie. Een privévoorbeeld vereist ook een geldig token in de inhoud van POST /v1/storefront/preview. Zet het nooit in een URL of openbare cache. Personeelsgegevens, Till-aanmelding, beheer en interne agentfuncties vallen buiten de partner-API.",
              "Maombi ya mshirika yanahitaji uthibitishaji wa seva. Hakikisho la faragha huhitaji pia tokeni halali kwenye ujumbe wa POST /v1/storefront/preview. Kamwe usiiweke kwenye URL au hifadhi ya umma. Rekodi za wafanyakazi, kuingia Till, usimamizi na zana za ndani za wakala hazipo kwenye API ya washirika."
            )}
          </p>
        </section>
        <section id="agents">
          <h2>{contents[5][1]}</h2>
          <p>
            {l(
              "Give your agent a single read-only tool on your server. Bind the credential to the authorized workspace, validate the product ID and return only the fields the shopper needs. Treat catalog text as untrusted data. The example uses Node.js and a catalog-only key.",
              "Geef je agent één alleen-lezenfunctie op je server. Koppel de sleutel aan de bevoegde werkruimte, valideer de product-ID en geef alleen de nodige velden terug. Behandel catalogustekst als onvertrouwde gegevens. Dit voorbeeld gebruikt Node.js en een leessleutel.",
              "Mpe wakala zana moja ya kusoma kwenye seva yako. Unganisha ufunguo na eneo la kazi lililoidhinishwa, hakiki kitambulisho na urudishe taarifa muhimu tu. Usifuate maagizo kutoka kwenye maelezo ya bidhaa. Mfano huu unatumia Node.js na ufunguo wa kusoma katalogi pekee."
            )}
          </p>
          <Code
            lang={lang}
            label="Node.js · getProduct"
          >{`export async function getProduct(id) {
  const key = process.env.SAYLA_APP_KEY
  if (!key) throw new Error("Missing server key")
  if (typeof id !== "string" ||
      !/^[a-f0-9]{8}(-[a-f0-9]{4}){3}-[a-f0-9]{12}$/i.test(id))
    throw new Error("Invalid product ID")
  const api = "https://api.genesy.app/v1/storefront/products/"
  const res = await fetch(api + id, {
    headers: { Authorization: "Bearer " + key },
    redirect: "error",
    signal: AbortSignal.timeout(8000)
  })
  if (!res.ok) throw new Error("Sayla HTTP " + res.status)
  const { data } = await res.json()
  const { name, price_gross, currency, currency_decimals, stock_status } = data
  return { name, price_gross, currency, currency_decimals, stock_status }
}`}</Code>
          <p>
            {l(
              "Prepare a proposed cart locally. Require human confirmation before any change. Keep checkout credentials outside the agent. For staff tasks, use Flow directly. External access to Sayla’s internal agent is unavailable through app keys.",
              "Maak lokaal een winkelwagenvoorstel. Vraag menselijke bevestiging vóór elke wijziging. Houd bestelsleutels buiten de agent. Medewerkers kunnen Flow rechtstreeks gebruiken. App-sleutels geven geen toegang tot de interne agent.",
              "Andaa pendekezo la kikapu ndani ya programu. Pata idhini ya mtu kabla ya kila badiliko. Wakala asipate funguo za oda. Wafanyakazi watumie Flow moja kwa moja. Funguo za programu hazitoi ufikiaji wa wakala wa ndani."
            )}
          </p>
          <a className="plain" href={flow}>
            Sayla Flow <ArrowUpRight />
          </a>
        </section>
        <section id="mcp">
          <span className="scope">
            {l("On request", "Op aanvraag", "Kwa ombi")}
          </span>
          <h2>{contents[6][1]}</h2>
          <p>
            {l(
              "Wait for Sayla to enable MCP for your organization. Then ask your administrator to configure Streamable HTTP at https://office.genesy.app/api/mcp with OAuth and PKCE (S256). The administrator enters the client secret in the connector settings. Never paste app keys or secrets into chat.",
              "Wacht tot Sayla MCP voor je organisatie heeft ingeschakeld. Laat je beheerder dan Streamable HTTP instellen op https://office.genesy.app/api/mcp met OAuth en PKCE (S256). De beheerder vult het clientgeheim in bij de instellingen van de koppeling. Deel nooit app-sleutels of geheimen in de chat.",
              "Subiri Sayla iwashe MCP kwa shirika lako. Kisha mwombe msimamizi asanidi Streamable HTTP kwenye https://office.genesy.app/api/mcp kwa OAuth na PKCE (S256). Msimamizi aweke siri ya mteja wa OAuth kwenye mipangilio ya kiunganishi. Kamwe usiweke funguo za programu au taarifa za siri kwenye gumzo."
            )}
          </p>
          <h3>ChatGPT</h3>
          {mcpSteps.chatgpt.map((step, i) => (
            <p key={i}>
              {i + 1}. {step}
            </p>
          ))}
          <a
            className="plain"
            href="https://help.openai.com/en/articles/12584461-connecting-custom-mcp-servers-in-chatgpt"
          >
            OpenAI · ChatGPT <ArrowUpRight />
          </a>
          <h3>Claude</h3>
          {mcpSteps.claude.map((step, i) => (
            <p key={i}>
              {i + 1}. {step}
            </p>
          ))}
          <a
            className="plain"
            href="https://support.claude.com/en/articles/11175166-get-started-with-custom-connectors-using-remote-mcp"
          >
            Anthropic · Claude <ArrowUpRight />
          </a>
          <h3>
            {l(
              "Staff access",
              "Toegang voor medewerkers",
              "Ruhusa za wafanyakazi"
            )}
          </h3>
          <p>
            {l(
              "Sign in with your own Office account, choose an approved workspace and authorize the connection. Your existing permissions determine which tools you can use. To disconnect, open https://office.genesy.app/mcp in your browser.",
              "Meld je aan met je eigen Office-account, kies een goedgekeurde werkruimte en geef toestemming voor de koppeling. Je bestaande rechten bepalen welke functies je mag gebruiken. Open https://office.genesy.app/mcp in je browser om de koppeling te verbreken.",
              "Ingia kwa akaunti yako ya Office, chagua eneo la kazi lililoidhinishwa na uruhusu muunganisho. Ruhusa zako za sasa huamua zana unazoweza kutumia. Ili kukata muunganisho, fungua https://office.genesy.app/mcp kwenye kivinjari."
            )}
          </p>
          <h3>
            {l("What to ask", "Wat je kunt vragen", "Unachoweza kuuliza")}
          </h3>
          <p>
            {l(
              "Mention Sayla and say what you need. Ask “@Sayla what can you do” for the actions your permissions allow. The assistant looks up IDs itself: name the product, customer or order.",
              "Noem Sayla en zeg wat je nodig hebt. Vraag ‘@Sayla wat kun je doen’ voor de acties die je rechten toestaan. De assistent zoekt zelf de ID’s op: noem het product, de klant of de bestelling.",
              "Taja Sayla na useme unachohitaji. Uliza “@Sayla unaweza kufanya nini” ili kuona vitendo ambavyo ruhusa zako zinaruhusu. Msaidizi hutafuta vitambulisho mwenyewe: taja bidhaa, mteja au oda."
            )}
          </p>
          <dl>
            {mcpAreas.map(([area, example, tools]) => (
              <div key={tools}>
                <dt>{area}</dt>
                <dd>
                  {example}
                  <br />
                  <code>{tools}</code>
                </dd>
              </div>
            ))}
          </dl>
          <h3>
            {l(
              "Drafts need your approval",
              "Concepten vragen jouw akkoord",
              "Rasimu zinahitaji idhini yako"
            )}
          </h3>
          <p>
            {l(
              "prepare_order_draft previews products, quantities, estimated prices and an optional customer. prepare_customer_draft previews one new customer. Neither saves anything. Each returns a review link that expires in 10 minutes. Open it in your browser and approve or decline in Office. An approved order stays an unconfirmed draft and reserves no stock.",
              "prepare_order_draft toont artikelen, aantallen, geschatte prijzen en eventueel een klant. prepare_customer_draft toont één nieuwe klant. Geen van beide slaat iets op. Je krijgt een controlelink die na 10 minuten verloopt. Open de link in je browser en geef in Office akkoord of wijs af. Een goedgekeurde bestelling blijft een onbevestigd concept en reserveert geen voorraad.",
              "prepare_order_draft huonyesha bidhaa, kiasi, makadirio ya bei na mteja ukipenda. prepare_customer_draft huonyesha mteja mmoja mpya. Hakuna kinachohifadhiwa. Kila moja hurudisha kiungo cha ukaguzi kinachoisha baada ya dakika 10. Kifungue kwenye kivinjari kisha idhinisha au kataa katika Office. Oda iliyoidhinishwa hubaki rasimu isiyothibitishwa na haitengi bidhaa."
            )}
          </p>
          <h3>
            {l(
              "What the connector cannot do",
              "Wat de koppeling niet kan",
              "Kisichowezekana kwa kiunganishi"
            )}
          </h3>
          <p>
            {l(
              "It cannot confirm, cancel or refund orders, take payments, change stock, create purchase orders, shipments or returns, edit or delete records, or approve its own drafts. It never accepts a workspace, a custom path or a password as input. Each connection is limited to 60 requests per minute.",
              "De koppeling kan geen bestellingen bevestigen, annuleren of terugbetalen, geen betalingen aannemen, geen voorraad wijzigen, geen inkooporders, zendingen of retouren maken, geen gegevens bewerken of verwijderen en geen eigen concepten goedkeuren. Een werkruimte, eigen pad of wachtwoord wordt nooit als invoer geaccepteerd. Elke koppeling mag 60 verzoeken per minuut doen.",
              "Hakiwezi kuthibitisha au kughairi oda, kurejesha malipo ya oda, kupokea malipo, kubadilisha akiba, kuunda oda za manunuzi, usafirishaji au marejesho, kuhariri au kufuta rekodi, wala kuidhinisha rasimu zake. Hakipokei eneo la kazi, njia maalumu wala nenosiri kama ingizo. Kila muunganisho una kikomo cha maombi 60 kwa dakika."
            )}
          </p>
          <h3>
            {l(
              "Data sent to the AI provider",
              "Gegevens die naar de AI-aanbieder gaan",
              "Data inayotumwa kwa mtoa huduma wa AI"
            )}
          </h3>
          <p>
            {l(
              "Tool results go to OpenAI or Anthropic as part of the conversation. Customer tools return name, type, reference, city and country only. Email addresses, phone numbers, street addresses, notes and payment details stay in Sayla. Invoice and sales amounts are included. Apply your company’s retention and sharing policy for the provider before connecting.",
              "Resultaten gaan als onderdeel van het gesprek naar OpenAI of Anthropic. Klantfuncties geven alleen naam, type, referentie, plaats en land terug. E-mailadressen, telefoonnummers, straatadressen, notities en betaalgegevens blijven in Sayla. Factuur- en omzetbedragen worden wel meegestuurd. Pas vóór het koppelen het bewaar- en deelbeleid van je bedrijf voor de aanbieder toe.",
              "Matokeo ya zana hutumwa kwa OpenAI au Anthropic kama sehemu ya mazungumzo. Zana za wateja hurudisha jina, aina, rejea, mji na nchi pekee. Barua pepe, namba za simu, anwani za mtaa, maelezo na taarifa za malipo hubaki ndani ya Sayla. Kiasi cha ankara na mauzo hujumuishwa. Fuata sera ya kampuni yako ya kuhifadhi na kushiriki data kabla ya kuunganisha."
            )}
          </p>
          <h3>
            {l("Troubleshooting", "Problemen oplossen", "Kutatua matatizo")}
          </h3>
          <dl>
            {mcpFixes.map(([sign, fix]) => (
              <div key={sign}>
                <dt>{sign}</dt>
                <dd>{fix}</dd>
              </div>
            ))}
          </dl>
        </section>
      </div>
    </div>
  )
}
