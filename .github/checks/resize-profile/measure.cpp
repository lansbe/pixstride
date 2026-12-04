#define VIPS_TRANSFORM_SCALE 64
#define VIPS_INTERPOLATE_SCALE 4096
#define VIPS_INTERPOLATE_SHIFT 12
#include "dot-reduce.h"
#include <algorithm>
#include <vector>
#include <array>
#include <cstdio>
#include <time.h>
extern "C" void vips_reduceh_uchar_hwy(unsigned char*,unsigned char*,int32_t,int32_t,int32_t,int16_t**,double,double);
static uint32_t rng=7593;
static uint32_t next(){rng^=rng<<13;rng^=rng>>17;rng^=rng<<5;return rng;}
static double cpu(){timespec t;clock_gettime(CLOCK_PROCESS_CPUTIME_ID,&t);return t.tv_sec+t.tv_nsec*1e-9;}
int main(){
    if (!dot_available()) { puts("hardware fallback"); return 0; }
    for (int coefficient=-32768;coefficient<=32767;++coefficient) {
        const int16_t short_weights[7]={int16_t(coefficient),int16_t(coefficient),int16_t(coefficient),int16_t(coefficient),int16_t(coefficient),int16_t(coefficient),int16_t(coefficient)};
        WeightGroup packed[2];
        if(pack_groups(short_weights,7,packed)!=(coefficient<=32639))return 3;
        if(coefficient<=32639)for(int j=0;j<4;++j) {
            const int lo=int8_t(packed[0].low>>(8*j)),hi=int8_t(packed[0].high>>(8*j));
            if(lo+256*hi!=coefficient)return 4;
        }
    }
    for(int n:{7,9,11,13,15,17,19,21,23,25,27,31,47}) for(int b:{3,4}) {
        std::vector<int16_t> coeff(n*65);
        std::array<int16_t*,65> row;
        const int g=(n+3)/4;
        std::vector<WeightGroup> packed(g*65);
        for (int phase=0;phase<=64;++phase) {
            row[phase]=coeff.data()+phase*n;
            for(int j=0;j<n;j++)row[phase][j]=int(next()%10001)-5000;
            pack_groups(row[phase],n,packed.data()+phase*g);
        }
        // Arbitrary signed/zero coefficients, noninteger phases and strides.
        int width=720;double scale=1.485175, start=2.227;
        std::vector<uint8_t> input(((int)(width*scale)+n+64)*b),base(width*b+32),trial(base.size()),scalar(width*b);
        for(auto &v:input)v=next();
        const auto fn=b==3 ? choose_dot_row<3>(n) : choose_dot_row<4>(n);
        auto run=[&](bool candidate){
            if(!candidate)vips_reduceh_uchar_hwy(base.data(),input.data(),n,width,b,row.data(),start,scale);
            else fn(trial.data(),input.data(),width,packed.data(),start,scale);
        };
        double pos=start;for(int x=0;x<width;x++,pos+=scale)for(int ch=0;ch<b;ch++){
            const auto *k=row[((((int)(pos*128))&127)+1)>>1];
            int sum=2048;for(int j=0;j<n;j++)sum+=k[j]*input[((int)pos+j)*b+ch];
            scalar[x*b+ch]=std::clamp(sum>>12,0,255);
        }
        run(false);run(true);
        if (!std::equal(scalar.begin(),scalar.end(),base.begin())||!std::equal(scalar.begin(),scalar.end(),trial.begin())){fprintf(stderr,"mismatch %d %d\n",n,b);return 2;}
        for(int rep=0;rep<8;rep++) for(int j=0;j<2;j++){
            int candidate=(rep+j)%2;double before=cpu();
            for(int loops=0;loops<650;loops++)run(candidate);
            printf("%d %d %d %d %.8f\n",n,b,rep,candidate,cpu()-before);
        }
    }
}
