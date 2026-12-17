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
            {l("Not yet live", "Nog niet beschikbaar", "Bado haijawashwa")}
          </span>
          <h2>{contents[6][1]}</h2>
          <p>
            {l(
              "Wait for Sayla to enable MCP for your organization. Then ask your administrator to configure Streamable HTTP at https://office.genesy.app/api/mcp with OAuth and PKCE (S256). The administrator enters the client secret in the connector settings. Never paste app keys or secrets into chat.",
              "Wacht tot Sayla MCP voor je organisatie heeft ingeschakeld. Laat je beheerder dan Streamable HTTP instellen op https://office.genesy.app/api/mcp met OAuth en PKCE (S256). De beheerder vult het clientgeheim in bij de instellingen van de koppeling. Deel nooit app-sleutels of geheimen in de chat.",
              "Subiri Sayla iwashe MCP kwa shirika lako. Kisha mwombe msimamizi asanidi Streamable HTTP kwenye https://office.genesy.app/api/mcp kwa OAuth na PKCE (S256). Msimamizi aweke siri ya mteja wa OAuth kwenye mipangilio ya kiunganishi. Kamwe usiweke funguo za programu au taarifa za siri kwenye gumzo."
            )}
          </p>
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
          <p>
            {l(
              "Find products with search_products, then use a product ID with check_stock. Use sales_summary for sales by currency and get_order_status for a single order ID.",
              "Zoek artikelen met search_products en gebruik een artikel-ID voor check_stock. Met sales_summary zie je de omzet per valuta. Met get_order_status bekijk je de status van één bestelling via de order-ID.",
              "Tafuta bidhaa kwa search_products kisha tumia kitambulisho cha bidhaa kwenye check_stock. Tumia sales_summary kuona mauzo kwa kila sarafu na get_order_status kuangalia hali ya oda moja kwa kitambulisho chake."
            )}
          </p>
          <p>
            {l(
              "Use prepare_order_draft to preview products, quantities and estimated prices. The review link expires in 10 minutes. Open the link in your browser and approve in Office to save the draft. The order stays unconfirmed and no stock is reserved.",
              "Bekijk artikelen, aantallen en geschatte prijzen met prepare_order_draft. De controlelink verloopt na 10 minuten. Open de link in je browser en geef in Office akkoord om het concept op te slaan. De bestelling blijft onbevestigd en er wordt geen voorraad gereserveerd.",
              "Tumia prepare_order_draft kuhakiki bidhaa, kiasi na makadirio ya bei. Kiungo cha ukaguzi kinaisha baada ya dakika 10. Rasimu huhifadhiwa tu ukiidhinisha kwenye ukurasa wa Office katika kivinjari. Hatua hii haithibitishi oda wala kutenga bidhaa."
            )}
          </p>
          <h3>ChatGPT</h3>
          <p>
            {l(
              "Use the preregistered OAuth client ID sayla-chatgpt for the custom app. Test with a small group before granting wider access.",
              "Gebruik voor de aangepaste app de vooraf geregistreerde OAuth-client-ID sayla-chatgpt. Test met een kleine groep voordat je meer mensen toegang geeft.",
              "Tumia kitambulisho cha mteja wa OAuth kilichosajiliwa mapema, sayla-chatgpt, kwa programu maalumu. Jaribu na kikundi kidogo kabla ya kuwapa wengine ruhusa."
            )}
          </p>
          <a
            className="plain"
            href="https://help.openai.com/en/articles/12584461-connecting-custom-mcp-servers-in-chatgpt"
          >
            OpenAI · ChatGPT <ArrowUpRight />
          </a>
          <h3>Claude</h3>
          <p>
            {l(
              "Use the preregistered OAuth client ID sayla-claude for the custom connector. Test both permitted and denied requests before granting wider access.",
              "Gebruik voor de aangepaste koppeling de vooraf geregistreerde OAuth-client-ID sayla-claude. Test toegestane en geweigerde verzoeken voordat je meer mensen toegang geeft.",
              "Tumia kitambulisho cha mteja wa OAuth kilichosajiliwa mapema, sayla-claude, kwa kiunganishi maalumu. Jaribu maombi yanayoruhusiwa na yanayokataliwa kabla ya kuwapa wengine ruhusa."
            )}
          </p>
          <a
            className="plain"
            href="https://support.claude.com/en/articles/11175166-get-started-with-custom-connectors-using-remote-mcp"
          >
            Anthropic · Claude <ArrowUpRight />
          </a>
        </section>
      </div>
    </div>
  )
}
