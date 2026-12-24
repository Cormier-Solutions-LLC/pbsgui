"""Refresh required order statuses. Never merge, retarget, or push a branch."""
import pathlib,json,subprocess as sp,sys
manifest_path=pathlib.Path(sys.argv[1]) if len(sys.argv)>1 else pathlib.Path(__file__).with_name('manifest.json')
m=json.loads(manifest_path.read_text()); repo=m['fork']; context='PBSGui upstream merge order'
def api(path,body=None):
    args=['gh','api',path]
    if body is not None: args+=['--method','POST','--input','-']
    p=sp.run(args,input=json.dumps(body).encode() if body is not None else None,stdout=sp.PIPE,stderr=sp.PIPE)
    if p.returncode: raise RuntimeError(p.stderr.decode())
    return json.loads(p.stdout)
refs={r['ref']:r for r in api(f'repos/{repo}/git/matching-refs/heads/codex/upstream-')}
for i,e in enumerate(m['layers']):
    ref=refs['refs/heads/'+e['branch']]
    if ref['object']['sha']!=e['head_sha']: raise RuntimeError('Head changed: '+e['branch'])
    allowed=i==0; reason='Layer 1 has no upstream predecessor.'
    if i:
        previous=m['layers'][i-1]; url=previous.get('upstream_pr','')
        allowed=False; reason=f'Waiting for layer {previous["order"]} to merge into sol1/main.'
        if url.startswith('https://github.com/sol1/pbsgui/pull/'):
            pr=api('repos/sol1/pbsgui/pulls/'+url.rsplit('/',1)[1])
            if pr.get('merged') and pr['base']['ref']=='main' and pr.get('merge_commit_sha'):
                compare=api('repos/sol1/pbsgui/compare/'+pr['merge_commit_sha']+'...main')
                allowed=compare['status'] in ['ahead','identical']
                if allowed: reason=f'Layer {previous["order"]} is confirmed merged into sol1/main.'
    api(f'repos/{repo}/statuses/{e["head_sha"]}',{'state':'success' if allowed else 'pending','context':context,'description':reason[:140],'target_url':'https://github.com/'+repo+'/blob/codex/upstream-series/docs/UPSTREAM-SERIES.md'})
    print(e['order'],'eligible' if allowed else 'blocked',flush=True)
