"""Çözünürlük ve arayüz ölçeği.

Arayüz 1600×900 "tasarım birimi" ile yazıldı; S katsayısı her şeyi gerçek
çözünürlüğe taşır. Yazılar gerçek boyutta yeniden çizildiği için germe yoktur,
bulanıklık olmaz.
"""
W, H = 1920, 1080
S = W / 1600


def px(v):
    """Tasarım birimini ekran pikseline çevirir."""
    return int(round(v * S))


def pxf(v):
    return v * S
