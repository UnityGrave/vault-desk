import http.server, json, sys, datetime, hashlib, base64, urllib.parse as U
CH={}; ROT=[0]; EXP=int(sys.argv[3]) if len(sys.argv)>3 else 3600
def gev(t,a,b,**k): return dict({'summary':t,'start':{'dateTime':a+'+08:00'},'end':{'dateTime':b+'+08:00'},'status':'confirmed'},**k)
GC={'me@x.test':[gev('💼 Career block','2026-12-25T14:00:00','2026-12-25T16:00:00',description='<b>Portfolio</b><br>Then LinkedIn'),gev('🎄 Christmas dinner','2026-12-25T18:30:00','2026-12-25T21:00:00',location='Home'),gev('Declined thing','2026-12-26T10:00:00','2026-12-26T11:00:00',attendees=[{'self':True,'responseStatus':'declined'}]),gev('🎬 Movie with friends','2026-12-30T11:00:00','2026-12-30T13:30:00')]+[gev('🏃 Treadmill','2026-12-%02dT10:05:00'%d,'2026-12-%02dT11:05:00'%d) for d in range(20,32)],'family#1@group.test':[gev('Family lunch','2026-12-27T12:00:00','2026-12-27T14:00:00'),{'summary':'New Year','start':{'date':'2027-01-01'},'end':{'date':'2027-01-02'}}],'holidays@test':[{'summary':'Rizal Day','start':{'date':'2026-12-30'},'end':{'date':'2026-12-31'}}]}
TASKS=[{"id":"6abc","project_id":"p4","content":"Dec 28: Buy printer ink","due":{"date":"2026-12-28"},"priority":3,"checked":False,"description":"Black only"},{"id":"6abd","project_id":"p2","content":"Return library book","due":{"date":"2026-12-25"},"priority":1,"checked":False,"description":""},{"id":"6abe","project_id":"p2","content":"Draft the thesis outline","due":{"date":"2027-01-06"},"priority":2,"checked":False,"description":"Three sections: background, method, plan.\nAsk the adviser which template to use, then send the first page before the group call."},{"id":"6abf","project_id":"p2","parent_id":"6abe","content":"Collect sources","due":{"date":"2027-01-02"},"priority":1,"checked":False,"description":""},{"id":"6abg","project_id":"p1","content":"Wrap the gifts","due":{"date":"2026-12-24"},"priority":1,"checked":False,"description":""},{"id":"6abh","project_id":"p3","content":"Finish the winter event","due":None,"priority":1,"checked":False,"description":"Two stages left"}]
TASKS.append({'id':'6abi','project_id':'p1','content':'Water the plants','due':{'date':'2026-12-25','is_recurring':True,'string':'every 3 days'},'priority':1,'checked':False,'description':''})
MODE = sys.argv[2] if len(sys.argv) > 2 else 'ok'
def ev(uid, title, start, end, rrule=''):
    return f"BEGIN:VEVENT\r\nUID:{uid}\r\nDTSTART;TZID=Asia/Manila:{start}\r\nDTEND;TZID=Asia/Manila:{end}\r\n{rrule}SUMMARY:{title}\r\nEND:VEVENT\r\n"
ICS = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//t//EN\r\nX-WR-CALNAME:Personal\r\nX-WR-TIMEZONE:Asia/Manila\r\n" + \
 ev('a','😴 Sleep','20261214T020000','20261214T100000','RRULE:FREQ=DAILY;UNTIL=20261227T155959Z\r\n') + \
 ev('b','🏃 Treadmill','20261214T100500','20261214T110500','RRULE:FREQ=DAILY\r\n') + \
 ev('c','🚿 Shower and care','20261214T110500','20261214T113500','RRULE:FREQ=DAILY\r\n') + \
 ev('d','💼 Career block','20261225T140000','20261225T160000') + ev('e','🎄 Christmas dinner','20261225T183000','20261225T210000') + \
 ev('f','🇯🇵 Japanese','20261214T213000','20261214T223000','RRULE:FREQ=DAILY\r\n') + ev('g','🍽️ Lunch','20261214T123000','20261214T131500','RRULE:FREQ=DAILY\r\n') + ev('h','💼 Group call','20270105T150000','20270105T160000') + ev('i','🎬 Movie with friends','20261230T190000','20261230T213000') + 'BEGIN:VEVENT\r\nUID:j\r\nDTSTART;VALUE=DATE:20270101\r\nDTEND;VALUE=DATE:20270102\r\nRRULE:FREQ=YEARLY\r\nSUMMARY:New Year\r\nEND:VEVENT\r\n' + "END:VCALENDAR\r\n"
class H(http.server.BaseHTTPRequestHandler):
    def out(s,o,c=200):
        b=json.dumps(o).encode(); s.send_response(c); s.send_header('Content-Type','application/json'); s.send_header('Content-Length',str(len(b))); s.end_headers(); s.wfile.write(b)
    def do_POST(s):
        raw=s.rfile.read(int(s.headers.get('Content-Length',0))).decode(); p=s.path
        if p=='/oauth/register':
            j=json.loads(raw); CH['reg']=j['redirect_uris'][0]; print('register',j['scope'],j['token_endpoint_auth_method'],flush=True); return s.out(dict(j,client_id='tdd_1',client_secret='sss'),201)
        if p.startswith('/api/v1/tasks'):
            b=json.loads(raw or '{}'); print('CHANGE',p[13:],json.dumps(b,ensure_ascii=False),flush=True)
            if MODE=='slow': import time; time.sleep(1.5)
            if MODE in('403','500'): return s.out({},int(MODE))
            if p.endswith('/quick'):
                w=b['text']; t={'id':'n%d'%len(TASKS),'project_id':'p0','content':w,'due':None,'priority':1,'checked':False,'description':''}
                if w.endswith(' tomorrow'): t['content']=w[:-9]; t['due']={'date':'2026-12-26'}
                TASKS.append(t); return s.out(t)
            q=p[14:].split('/'); t=next((x for x in TASKS if x['id']==q[0]),None)
            if not t: return s.out({},404)
            if q[1:]==['close']:
                if (t['due'] or {}).get('is_recurring'): t['due']['date']=str(datetime.date.fromisoformat(t['due']['date'])+datetime.timedelta(3)); return s.out(None)
                for x in TASKS:
                    if x is t or x.get('parent_id')==t['id']: x['checked']=True
                return s.out(None)
            if q[1:]==['reopen']: t['checked']=False; return s.out(None)
            if q[1:]==['move']:
                if 'parent_id' in b: t['parent_id']=b['parent_id']; t['project_id']=next(x['project_id'] for x in TASKS if x['id']==b['parent_id'])
                else: t['project_id']=b['project_id']; t.pop('parent_id',None)
                return s.out(t)
            d=b.pop('due_string',None); b.pop('due_lang',None)
            if d=='no date': t['due']=None
            elif d and 'blah' in d: return s.out({'error':'Due date is invalid'},400)
            elif d: t['due']={'date':'2027-01-01','string':d}
            if 'due_date' in b: t['due']={'date':b.pop('due_date')}
            if 'due_datetime' in b: t['due']={'date':b.pop('due_datetime')}
            t.update(b); return s.out(t)
        f=dict(U.parse_qsl(raw)); print('POST',p,f.get('grant_type'),flush=True)
        if p=='/token':
            if f.get('grant_type')=='authorization_code':
                ok=base64.urlsafe_b64encode(hashlib.sha256(f['code_verifier'].encode()).digest()).decode().rstrip('=')==CH.get('g') and f['code']=='4/g c' and f['redirect_uri']==CH.get('gr')
                return s.out({'access_token':'ga0','refresh_token':'gr0','expires_in':EXP,'scope':'https://www.googleapis.com/auth/calendar.readonly https://www.googleapis.com/auth/tasks.readonly'} if ok else {'error':'invalid_grant'},200 if ok else 400)
            if MODE=='ended': return s.out({'error':'invalid_grant'},400)
            return s.out({'access_token':'ga1','expires_in':3600})
        if p=='/oauth/access_token':
            if f.get('client_secret')!='sss': return s.out({'error':'invalid_client'},400)
            if f['grant_type']=='authorization_code': ok=f['code']=='tcode' and f['redirect_uri']==CH.get('reg')
            else: ok=f['refresh_token']=='tr%d'%ROT[0]
            if not ok: print('BAD',flush=True); return s.out({'error':'invalid_grant'},400)
            ROT[0]+=1; return s.out({'access_token':'ta%d'%ROT[0],'refresh_token':'tr%d'%ROT[0],'expires_in':EXP if f['grant_type']!='refresh_token' else 3600,'token_type':'Bearer'})
        s.out({})
    def do_GET(s):
        u=U.urlparse(s.path); q=dict(U.parse_qsl(u.query)); a=s.headers.get('Authorization','')
        if u.path=='/o/oauth2/v2/auth':
            CH['g']=q['code_challenge']; CH['gr']=q['redirect_uri']; s.send_response(302); s.send_header('Location',q['redirect_uri']+('/?error=access_denied&state=' if MODE=='deny' else '/?code=4%2Fg+c&state=')+U.quote(q['state'])); s.end_headers(); return
        if u.path=='/oauth/authorize': s.send_response(302); s.send_header('Location',q['redirect_uri']+'?code=tcode&state='+U.quote(q['state'])); s.end_headers(); return
        if u.path.startswith('/calendar/v3') or u.path.startswith('/tasks/v1'):
            print(u.path[:60],a,flush=True)
            if not a.startswith('Bearer ga'): return s.out({},401)
            if u.path.endswith('calendarList'): return s.out({'items':[{'id':'me@x.test','summary':'me@x.test','summaryOverride':'Personal/Self-Care','primary':True},{'id':'family#1@group.test','summary':'Family','selected':True},{'id':'holidays@test','summary':'Holidays in the Philippines'}]})
            if '/calendars/' in u.path: return s.out({'items':GC[U.unquote(u.path.split('/')[4])]})
            if u.path.endswith('/lists'): return s.out({'items':[{'id':'L1','title':'My Tasks'}]})
            return s.out({'items':[{'id':'t1','title':'Dec 29: Finish the reading','due':'2026-12-29T00:00:00.000Z','status':'needsAction','notes':'Chapter 4'},{'id':'t2','title':'','status':'needsAction'},{'id':'t3','title':'Highlight it','parent':'t1','status':'needsAction'}]})
        print(s.path.split('?')[0][:40], 'auth' if s.headers.get('Authorization') else '-', flush=True)
        if MODE == '401': s.send_response(401); s.end_headers(); return
        if s.path.startswith('/calendar'): b, t = ICS.encode(), 'text/calendar'
        elif s.path.startswith('/api/v1/projects'): b, t = json.dumps({'results':[{'id':'p%d'%i,'name':n,'child_order':i,'inbox_project':n=='Inbox'} for i,n in enumerate(['Inbox','Personal','School','Gaming','Shopping'])],'next_cursor':None}).encode(), 'application/json'
        else: b, t = json.dumps({"results":[x for x in TASKS if not x["checked"]],"next_cursor":None}).encode(), 'application/json'
        s.send_response(200); s.send_header('Content-Type', t); s.send_header('Content-Length', str(len(b))); s.end_headers(); s.wfile.write(b)
    def log_message(*a): pass
http.server.ThreadingHTTPServer(('127.0.0.1', int(sys.argv[1])), H).serve_forever()
