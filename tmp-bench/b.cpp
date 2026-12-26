#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <vector>
#include <thread>
#include <atomic>
#include <chrono>
#include "randomx.h"
#include "aes_hash.hpp"
using C=std::chrono::steady_clock;
static double s(C::time_point a){return std::chrono::duration<double>(C::now()-a).count();}
int main(){
  unsigned n=std::thread::hardware_concurrency();
  size_t N=2<<20; char*b=(char*)_aligned_malloc(N,64); alignas(64) char st[64]={1},h[64]; memset(b,1,N);
  double bf=1e9,bh=1e9;
  for(int r=0;r<20;r++){auto a=C::now();for(int i=0;i<20;i++)fillAes1Rx4<false>(st,N,b);double f=s(a);a=C::now();for(int i=0;i<20;i++)hashAes1Rx4<false>(b,N,h);double g=s(a);if(f<bf)bf=f;if(g<bh)bh=g;}
  printf("one 2 MB fill %.3f ms, hash %.3f ms\n",bf/20*1e3,bh/20*1e3);
  auto fl=randomx_get_flags(); printf("flags %d\n",(int)fl);
  auto*c=randomx_alloc_cache(fl); randomx_init_cache(c,"key",3);
  auto*d=randomx_alloc_dataset(fl); if(!d){puts("no dataset");return 1;}
  unsigned long items=randomx_dataset_item_count(); auto a=C::now(); std::vector<std::thread> t;
  for(unsigned i=0;i<n;i++)t.emplace_back([=]{unsigned long x=items/n*i,y=i+1==n?items:items/n*(i+1);randomx_init_dataset(d,c,x,y-x);}); for(auto&x:t)x.join();
  printf("dataset %.1f s\n",s(a));
  for(unsigned k: {1u,n,1u,n}){ std::atomic<long> tot{0}; t.clear(); a=C::now();
    for(unsigned i=0;i<k;i++)t.emplace_back([&,i]{auto*vm=randomx_create_vm((randomx_flags)(fl|RANDOMX_FLAG_FULL_MEM),nullptr,d);unsigned long long v[2]={i,0};char o[32];while(s(a)<5){randomx_calculate_hash(vm,v,16,o);v[1]++;tot++;}randomx_destroy_vm(vm);}); for(auto&x:t)x.join();
    printf("%u threads: %.0f tries a second\n",k,tot/s(a)); }
}
