#include <dav1d/dav1d.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
static double cpu(void){struct timespec ts;clock_gettime(CLOCK_PROCESS_CPUTIME_ID,&ts);return ts.tv_sec+1e-9*ts.tv_nsec;}
int main(int argc,char **argv){
 if(argc!=3)return 1;
 FILE *f=fopen(argv[1],"rb");if(!f||fseek(f,0,SEEK_END))return 2;
 long n=ftell(f);if(n<=0||n>64*1024*1024||fseek(f,0,SEEK_SET))return 3;
 uint8_t *src=malloc((size_t)n);if(!src||fread(src,1,(size_t)n,f)!=(size_t)n)return 4;fclose(f);
 const int rounds=atoi(argv[2]);double total=0;
 for(int i=0;i<rounds;i++){
  const double start=cpu();Dav1dSettings s;dav1d_default_settings(&s);s.n_threads=1;s.max_frame_delay=1;
  Dav1dContext *ctx=NULL;Dav1dData packet={0};Dav1dPicture pic={0};
  if(dav1d_open(&ctx,&s))return 5;
  uint8_t *input=dav1d_data_create(&packet,(size_t)n);if(!input)return 6;memcpy(input,src,(size_t)n);
  if(dav1d_send_data(ctx,&packet)||dav1d_get_picture(ctx,&pic))return 7;
  total+=cpu()-start;
  if(i==0){
   for(int c=0;c<(pic.p.layout==DAV1D_PIXEL_LAYOUT_I400?1:3);c++){
    int sx=c&&pic.p.layout!=DAV1D_PIXEL_LAYOUT_I444,sy=c&&pic.p.layout==DAV1D_PIXEL_LAYOUT_I420;
    size_t row=((pic.p.w+sx)>>sx)*(pic.p.bpc>8?2:1);
    for(int y=0;y<((pic.p.h+sy)>>sy);y++)if(fwrite((uint8_t*)pic.data[c]+(ptrdiff_t)y*pic.stride[c!=0],1,row,stdout)!=row)return 8;
   }
  }
  double end=cpu();dav1d_picture_unref(&pic);dav1d_data_unref(&packet);dav1d_close(&ctx);total+=cpu()-end;
 }
 fprintf(stderr,"%.9f\n",total/rounds);
 free(src);return 0;
}
