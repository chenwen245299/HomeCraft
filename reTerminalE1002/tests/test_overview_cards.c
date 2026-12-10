// Exercise the actual E1002 renderer through missing, failed and recovered snapshots.
#include "dashboard.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

static const int left[]={16,204,392};
static const unsigned providers[]={PROVIDER_CODEX,PROVIDER_ARGUS,PROVIDER_EXTRA1};
static struct {unsigned slot;int x,y;char value[80];} texts[64];
static unsigned count;

void overview_cards_text(color_canvas_t *c,int x,int y,const char *value,const bitmap_font_t *font,uint8_t ink)
{
    for(unsigned i=0;i<3;++i)if(x>=left[i]&&x<left[i]+174&&y>=44&&y<246){
        if(x+color_text_width(value,font)>left[i]+174){fprintf(stderr,"Card %u text %s x=%d right=%d limit=%d y=%d\n",i,value,x,x+color_text_width(value,font),left[i]+174,y);assert(0);}
        assert(count<64);texts[count].slot=i;texts[count].x=x;texts[count].y=y;
        snprintf(texts[count++].value,sizeof(texts[0].value),"%s",value);
        assert(color_font_covers(value,font));break;
    }
    color_text(c,x,y,value,font,ink);
}
static unsigned occurrences(unsigned slot,const char *value)
{
    unsigned n=0;for(unsigned i=0;i<count;++i)if(texts[i].slot==slot&&!strcmp(texts[i].value,value))++n;return n;
}
static void render(const dashboard_state_t *s)
{
    uint8_t guarded[FRAME_BYTES+32];memset(guarded,0xA5,sizeof(guarded));
    color_canvas_t c={guarded+16};count=0;dashboard_render(&c,s);
    assert(occurrences(0,"Codex")==1&&occurrences(1,"Argus")==1);
    assert(occurrences(2,"DeepSeek")==1&&occurrences(2,"Harness")==1);
    for(unsigned slot=0;slot<3;++slot){
        const usage_record_t *r=&s->usage[providers[slot]];
        bool known=r->has_data&&r->status==USAGE_OK;
        if(!known)assert(occurrences(slot,"--")>=3);
        if(!r->configured)assert(occurrences(slot,"等待同步")==1);
        else if(r->status!=USAGE_OK)assert(occurrences(slot,usage_status_text(r->status))==1);
        else if(r->has_data&&s->now-r->fetched_at>900)assert(occurrences(slot,"旧数据")==1);
        if(slot)assert(occurrences(slot,"今日")==1&&occurrences(slot,"本周")==1&&occurrences(slot,"本月")==1);
    }
    for(unsigned i=0;i<16;++i)assert(guarded[i]==0xA5&&guarded[FRAME_BYTES+16+i]==0xA5);
}
int main(void)
{
    dashboard_state_t s={.now=1792999800,.battery_mv=-1,.charge=CHARGE_UNKNOWN};
    for(unsigned p=0;p<PROVIDER_COUNT;++p)usage_record_init(&s.usage[p]);
    render(&s);unsigned cases=1;
    dashboard_state_t ready=s;
    for(unsigned i=0;i<3;++i){usage_record_t *r=&ready.usage[providers[i]];
        r->configured=r->has_data=true;r->status=USAGE_OK;r->fetched_at=s.now;
        r->token_day=20261026;r->daily_tokens=14200000;r->token_week=20261026;r->weekly_tokens=123456789;
        r->token_month=20261001;r->monthly_tokens=2345678901LL;
        r->windows[0]=(quota_window_t){570,300,s.now+3600};r->windows[1]=(quota_window_t){840,10080,s.now+86400};
    }
    render(&ready);++cases;
    for(unsigned slot=0;slot<3;++slot)for(unsigned status=0;status<=USAGE_ACCESS_DENIED;++status){
        dashboard_state_t failed=ready;
        usage_record_t incoming;usage_record_init(&incoming);
        incoming.configured=status!=USAGE_NOT_CONFIGURED;incoming.has_data=status==USAGE_OK;
        incoming.status=status;incoming.fetched_at=s.now+1;
        assert(usage_display_update(&failed.usage[providers[slot]],&incoming));render(&failed);++cases;
        assert(usage_display_update(&failed.usage[providers[slot]],&ready.usage[providers[slot]]));
        assert(failed.usage[providers[slot]].status==status);render(&failed);++cases;
        usage_record_t recovered=ready.usage[providers[slot]];recovered.fetched_at=s.now+2;
        assert(usage_display_update(&failed.usage[providers[slot]],&recovered));render(&failed);++cases;
        if(status!=USAGE_OK){
            // A failure packet carrying old numeric fields must still display unknowns.
            failed.usage[providers[slot]]=ready.usage[providers[slot]];
            failed.usage[providers[slot]].status=status;render(&failed);++cases;
        }
    }
    for(unsigned i=0;i<3;++i)ready.usage[providers[i]].fetched_at=s.now-172800;
    ready.connected=false;render(&ready);++cases;
    for(unsigned i=0;i<3;++i)ready.usage[providers[i]].daily_tokens=0;
    render(&ready);++cases;
    printf("E1002 fixed cards: %u renders; stable titles/order/width, all statuses, placeholders, stale packet rejection, recovery, font coverage and frame guards passed.\n",cases);
}
