#include <stdio.h>
#include <stdint.h>
#include <string.h>
#include "src/dsp/lossless_enc.c"
static uint32_t pick(uint32_t *s) { return *s = *s * 1664525 + 1013904223; }
static void oracle(const uint32_t *a,const uint32_t *b,int n,VP8LBitEntropy *e,VP8LStreaks *s) {
    VP8LBitEntropyInit(e); memset(s,0,sizeof *s);
    for (int i=0;i<n;) {
        uint32_t v = a[i]+(b?b[i]:0);
        int j=i+1;
        while(j<n && a[j]+(b?b[j]:0)==v) ++j;
        int len=j-i;
        if(v) {
            e->sum+=v*len; e->entropy+=VP8LFastSLog2(v)*len; e->nonzeros+=len; e->nonzero_code=i;
            if(e->max_val<v)e->max_val=v;
        }
        if(len>3) ++s->counts[v!=0];
        s->streaks[v!=0][len>3]+=len;
        i=j;
    }
    e->entropy=VP8LFastSLog2(e->sum)-e->entropy;
}
int main(void) {
    uint32_t a[1024],b[1024],seed=0x7ba91d;
    VP8LFastSLog2Slow=FastSLog2Slow_C;
    for(unsigned trial=0;trial<16000;++trial) {
        int n=1+(pick(&seed)>>7)%1024;
        for(int i=0;i<n;++i) {
            uint32_t v=pick(&seed)>>13,z=pick(&seed)>>15;
            switch(trial%8) {
            case 0:a[i]=v%5;b[i]=z%5;break;
            case 1:a[i]=i%16<4?0:1+i%3;b[i]=0;break;
            case 2:a[i]=(i/4)%3+(v%7==0);b[i]=0;break;
            case 3:a[i]=v%13==0?z:0;b[i]=i==n-1;break;
            case 4:a[i]=v%120+1;b[i]=z%5;break;
            case 5:a[i]=i%32?0:v;b[i]=0;break;
            case 6:a[i]=v%20000;b[i]=z%15000;break;
            default:a[i]=b[i]=trial%16==7?0:23;break;
            }
        }
        for(int k=0;k<2;++k) {
            VP8LBitEntropy w,e; VP8LStreaks s,t;
            oracle(a,k?b:NULL,n,&w,&t);
            if(k) GetCombinedEntropyUnrefined_C(a,b,n,&e,&s); else GetEntropyUnrefined_C(a,n,&e,&s);
            if(e.sum!=w.sum || e.max_val!=w.max_val || e.nonzeros!=w.nonzeros ||
               e.entropy!=w.entropy || e.nonzero_code!=w.nonzero_code || memcmp(&s,&t,sizeof s)) return 1;
        }
    }
    puts("32000 complete zero/nonzero streak and entropy comparisons passed");
    return 0;
}
