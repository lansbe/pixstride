#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>
#include <time.h>
#include <libdeflate.h>
#include <isa-l/igzip_lib.h>

struct strip { uint32_t in,out; unsigned char *data; };
static double now(void) {struct timespec t;clock_gettime(CLOCK_PROCESS_CPUTIME_ID,&t);return t.tv_sec+t.tv_nsec*1.e-9;}
int main(int argc, char **argv) {
    if(argc!=2)return 1;
    FILE *file=fopen(argv[1],"rb");
    if(!file)return 2;
    struct strip strips[2048];int count=0;unsigned largest=0;
    struct libdeflate_decompressor *lib=libdeflate_alloc_decompressor();
    struct inflate_state *isal=malloc(sizeof(*isal));
    while(count<2048 && fread(&strips[count].in,4,1,file)) {
        struct strip *s=strips+count++;
        if(!fread(&s->out,4,1,file) || s->out>64*1024*1024 || s->in>64*1024*1024) return 3;
        if(s->out>largest)largest=s->out;
        s->data=malloc(s->in);
        if(fread(s->data,1,s->in,file)!=s->in) return 4;
    }
    if (!feof(file) || !count) return 8;
    fclose(file);unsigned char *a=malloc(largest),*b=malloc(largest);
    for(int rep=0;rep<8;rep++)for(int switcher=0;switcher<2;switcher++){
        int mode=(rep+switcher)%2;double start=now();uint64_t bytes=0;
        for(int iter=0;iter<12;iter++)for(int i=0;i<count;i++){
            const struct strip *s=strips+i;
            if(mode==0 || rep==0) {
                size_t used=0,out=0;
                if(libdeflate_zlib_decompress_ex(lib,s->data,s->in,a,s->out,&used,&out) || used!=s->in || out!=s->out)return 5;
            }
            if(mode==1 || rep==0){
                isal_inflate_init(isal);isal->crc_flag=ISAL_ZLIB;
                isal->next_in=s->data;isal->avail_in=s->in;
                isal->next_out=b;isal->avail_out=s->out;
                if(isal_inflate_stateless(isal)!=ISAL_DECOMP_OK || isal->avail_in || isal->total_out!=s->out)return 6;
            }
            if(!rep && memcmp(a,b,s->out))return 7;
            bytes+=s->out;
        }
        if(rep)printf("%d %s %.1f MiB/s\n",rep,mode?"ISA-L":"libdeflate",bytes/(now()-start)/(1024.*1024.));
    }
    return 0;
}
