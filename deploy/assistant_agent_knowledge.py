"""Public, reviewed search material only. Access-controlled steps stay in Office."""
import hashlib
import json
import re
import time
from urllib.parse import urlencode

BASE = '/v1/convai/knowledge-base'
MODEL = 'multilingual_e5_large_instruct'
PREFIX = 'Sayla-guides-'
MANAGED = re.compile(r'Sayla-guides-[a-z]+-(en|nl|sw)-[0-9a-f]{64}')
PUBLIC = {'shop_checkout', 'shop_passport', 'landing', 'history', 'flow_explore'}


def documents(here):
    root = here.parent / 'packages/i18n/messages/voice/help'
    modules = json.loads((root / 'modules.json').read_text())
    ids = [topic for topics in modules.values() for topic in topics]
    docs = {}
    if len(ids) != len(set(ids)):
        raise SystemExit('refused: duplicate guide assignment')
    for locale in ('en', 'nl', 'sw'):
        data = json.loads((root / (locale + '.json')).read_text())
        if set(data['topics']) != set(ids) or set(data['summaries']) != set(modules):
            raise SystemExit('refused: incomplete guide translation for ' + locale)
        for module, topics in modules.items():
            lines = ['Sayla / %s / %s' % (module, locale), data['summaries'][module]]
            for topic in topics:
                guide = data['topics'][topic]
                lines.append('help: ' + topic + '\n' + ' · '.join(guide['questions']))
                if topic in PUBLIC:
                    lines.append(guide['answer'])
            text = '\n\n'.join(lines)
            digest = hashlib.sha256(text.encode()).hexdigest()
            name = '%s%s-%s-%s' % (PREFIX, module, locale, digest)
            if not MANAGED.fullmatch(name) or len(text.encode()) < 500:
                raise SystemExit('refused: invalid guide or below RAG minimum: ' + module + '/' + locale)
            docs[name] = text
    return docs


def digest(docs):
    return hashlib.sha256('\n'.join(sorted(docs)).encode()).hexdigest()


def sync(call, die, docs, attached, apply):
    """Stage immutable text documents, then return one complete binding list for the agent PATCH."""
    if not isinstance(attached, list) or not all(isinstance(d, dict) for d in attached):
        die('invalid agent knowledge base')
    unmanaged = [d for d in attached if d.get('type') != 'text' or not MANAGED.fullmatch(str(d.get('name')))]
    if not docs:
        return unmanaged, False
    found = {}
    query = {'search': PREFIX, 'page_size': 100}
    seen = set()
    while True:
        page = call('GET', BASE + '?' + urlencode(query), 'knowledge inventory')
        if not isinstance(page.get('documents'), list):
            die('invalid knowledge inventory')
        for row in page['documents']:
            name = row.get('name')
            if name not in docs:
                continue
            if row.get('type') != 'text' or name in found:
                die('ambiguous managed guide in knowledge inventory')
            found[name] = row.get('id')
        if not page.get('has_more'):
            break
        cursor = page.get('next_cursor')
        if not isinstance(cursor, str) or not cursor or cursor in seen:
            die('invalid knowledge inventory cursor')
        seen.add(cursor)
        query['cursor'] = cursor
    pending = []
    needs_index = False
    bindings = []
    for name, text in docs.items():
        label = name[:-65]
        if name not in found:
            print('  %s: create + index' % label)
            if not apply:
                continue
            found[name] = call('POST', BASE + '/text', 'guide create', {'name': name, 'text': text}).get('id')
        doc_id = found[name]
        if not isinstance(doc_id, str) or not re.fullmatch(r'[A-Za-z0-9_-]{1,200}', doc_id):
            die('invalid managed guide id')
        path = BASE + '/' + doc_id
        if call('GET', path + '/content', 'guide content') != text:
            die('managed guide content differs from reviewed source: ' + label)
        index = path + '/rag-index'
        if status(call, index) != 'succeeded':
            needs_index = True
            print('  %s: index not ready' % label)
            if apply:
                result = call('POST', index, 'guide index', {'model': MODEL})
                if str(result.get('status')).lower() == 'failed':
                    die('guide indexing failed: ' + label)
                pending.append(index)
        bindings.append({'id': doc_id, 'name': name, 'type': 'text', 'usage_mode': 'auto'})
    deadline = time.monotonic() + 180
    while pending:
        for index in pending[:]:
            state = status(call, index)
            if state == 'succeeded':
                pending.remove(index)
            elif state in ('failed', 'deleted', 'unsupported', 'error'):
                die('guide indexing failed; agent was not updated')
        if pending:
            if time.monotonic() >= deadline:
                die('guide indexing timed out; agent was not updated')
            time.sleep(2)
    if not apply and len(bindings) != len(docs):
        print('  knowledge base: %d existing unmanaged bindings, %d managed guides planned' % (len(unmanaged), len(docs)))
        # A dry run has no provider IDs for new guides. Never present this partial list as a proposed patch.
        return attached, True
    return unmanaged + bindings, needs_index


def status(call, index):
    indexes = call('GET', index, 'guide indexes').get('indexes', [])
    return next((str(i.get('status')).lower() for i in indexes if i.get('model') == MODEL), None)
