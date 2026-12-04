#include <vips/vips.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

static double cpu(void) {
    struct timespec t; clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &t);
    return t.tv_sec + 1e-9 * t.tv_nsec;
}
int main(int argc, char **argv) {
    if (VIPS_INIT("affine-test") || argc != 2) return 1;
    vips_concurrency_set(1); vips_cache_set_max(0);
    const int repeat = atoi(argv[1]);
    const double configs[][6] = {{1.6,2,0,0,.51,-.25},{.8,2,0,0,.1,.4},{2,1,0,0,-.25,.1},
        {.3,.7,0,0,0,0},{1.05,1.07,0,0,-1.3,2.2},{-.9,2,0,0,0,0},{1,1,.15,-.2,.1,.4},
        {3.1,1.01,0,0,.4999,.5001},{1,3,0,0,19.5,-16.5}};
    for (int bands=1;bands<=5;bands++) for(int conf=0;conf<9;conf++) for (int narrow=0;narrow<2;narrow++) {
        int w=narrow?7:231, h=narrow?13:158;
        size_t n=(size_t)bands*w*h;
        unsigned char *data=g_malloc(n);uint32_t v=783;
        for(size_t i=0;i<n;i++){v=v*1664525u+1013904223u;data[i]=(v >> 24) ^ (i/17);}
        VipsImage *im=vips_image_new_from_memory(data,n,w,h,bands,VIPS_FORMAT_UCHAR);
        VipsInterpolate *inter=vips_interpolate_new("bicubic");
        if(!im || !inter)return 2;
        const double *c=configs[conf];unsigned char *last=NULL;size_t len=0;double elapsed=0;
        for(int rep=0;rep<repeat;rep++) {
            VipsImage *out=NULL;double begin=cpu();
            if(vips_affine(im,&out,c[0],c[2],c[3],c[1],"interpolate",inter,
                 "odx",c[4],"ody",c[5],"premultiplied",TRUE,"extend",
                 (conf & 1)?VIPS_EXTEND_MIRROR:VIPS_EXTEND_COPY,NULL))return 3;
            g_free(last);last=vips_image_write_to_memory(out,&len);g_object_unref(out);
            if(!last)return 4;
            elapsed+=cpu()-begin;
        }
        gchar *hash=g_compute_checksum_for_data(G_CHECKSUM_SHA256,last,len);
        printf("%d %d %d %zu %s %.9f\n",bands,conf,narrow,len,hash,elapsed);
        g_free(hash);g_free(last);g_object_unref(inter);g_object_unref(im);g_free(data);
    }
    vips_shutdown();return 0;
}
