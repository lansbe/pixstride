#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <stdlib.h>
#include <unistd.h>
#include <sys/mman.h>
#include <time.h>
#include "compare.h"
enum { N=512*1024 };
static void __attribute__((noinline)) process(unsigned char *dst, const unsigned char *src,int width,int a,int b,int mode) {
#define RUN(A,B) do {if(mode) swap_channels(src,dst,width,A,B);else original_swap(src,dst,width,A,B);} while (0)
    if(a==3)RUN(3,3);else if(b==3)RUN(4,3);else RUN(4,4);
}
static uint64_t now(void){struct timespec t;clock_gettime(CLOCK_THREAD_CPUTIME_ID,&t);return (uint64_t)t.tv_sec*1000000000+t.tv_nsec;}
static unsigned char *guard(void){unsigned char *p=mmap(NULL,N+4096,PROT_READ|PROT_WRITE,MAP_PRIVATE|MAP_ANONYMOUS,-1,0);if(p==MAP_FAILED||mprotect(p+N,4096,PROT_NONE))abort();return p;}
int main(void){
    unsigned char *src=guard(),*base=guard(),*trial=guard();
    for(int i=0;i<N;i++)src[i]=(i*19+(i>>3))&255;
    const int widths[]={1,17,63,157,605,1335,2404,4004,8192};
    for(int a=3;a<=4;a++)for(int b=3;b<=a;b++){
        for(int width=0;width<257;width++){
            unsigned char *s=src+N-width*a, *x=base+N-width*b,*y=trial+N-width*b;
            x[-1]=y[-1]=41;process(x,s,width,a,b,0);process(y,s,width,a,b,1);
            if(memcmp(x,y,width*b)||y[-1]!=41)return 1;
            for(int i=0;i<width;i++)if(y[i*b]!=s[i*a+2]||y[i*b+1]!=s[i*a+1]||y[i*b+2]!=s[i*a]||(b==4&&y[i*b+3]!=s[i*a+3]))return 2;
        }
        for(unsigned w=0;w<sizeof(widths)/sizeof(*widths);w++){
            int width=widths[w], repeats=1000000/width;
            for(int rep=0;rep<9;rep++){uint64_t ns[2];
                for(int side=0;side<2;side++){int k=(side+rep)%2;uint64_t t=now();
                    for(int i=0;i<repeats;i++)process(k?trial:base,src+(i%7),width,a,b,k);
                    ns[k]=now()-t;
                }
                if(memcmp(trial,base,width*b))return 3;
                printf("%d %d %d %d %lu %lu\n",a,b,width,rep,(unsigned long)ns[0],(unsigned long)ns[1]);
            }
        }
    }
    printf("guarded_widths=257 layouts=3 vbmi=%d\n",!!__builtin_cpu_supports("avx512vbmi"));return 0;
}
